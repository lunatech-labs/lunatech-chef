//! The monthly report mail (E-01, B-02): what is sent, to whom, and the port that sends it.
//! Pure: the SMTP session is `integrations::mail`'s.
//!
//! Legacy: `MRJob.kt:49-60` (the message), `MonthlyReportConfig.kt` (from, to, subject). How the
//! legacy's mailer (simple-java-mail) reads `EMAIL_RECIPIENTS` is not written anywhere in the
//! repository: `tests/fixtures/jvm/oracle-mail.jsh` runs it and `jvm-oracle-mail.json` holds its
//! answers for 70 strings; [`parse_recipients`] gives the same.

use super::BoxFuture;

/// A failed mail: the message is what the job logs (the legacy's exception message).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailError(pub String);

impl std::fmt::Display for MailError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// `MonthlyReportConfig`: the sender, the recipients as configured (`EMAIL_RECIPIENTS`) and the subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailSettings {
    pub from: String,
    pub to: String,
    pub subject: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub file_name: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// One message: plain text and one attachment, every recipient in `To` under one display name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mail {
    pub from: String,
    pub to_name: String,
    pub to: Vec<String>,
    pub subject: String,
    pub text: String,
    pub attachment: Attachment,
}

/// Sends a mail. Implemented in `integrations` (lettre), held by the job that sends.
pub trait Mailer: Send + Sync {
    fn send<'a>(&'a self, mail: &'a Mail) -> BoxFuture<'a, Result<(), MailError>>;
}

/// `RecipientsBuilder().withRecipients("Lunatech Chef Reports", true, TO, to)`: the display name
/// given to every recipient (`MRJob.kt:55`).
pub const RECIPIENT_NAME: &str = "Lunatech Chef Reports";

/// `MRJob.kt:49-60`: the message of the monthly job. `month_name` is `Month.name` (`NOVEMBER`).
/// The recipients are read as the legacy's mailer reads them; an address it refuses is an error
/// and nothing is sent.
pub fn monthly_report_mail(
    settings: &MailSettings,
    month_name: &str,
    workbook: Vec<u8>,
) -> Result<Mail, MailError> {
    Ok(Mail {
        from: settings.from.clone(),
        to_name: RECIPIENT_NAME.to_owned(),
        to: parse_recipients(&settings.to)?,
        subject: settings.subject.clone(),
        text: format!(
            "Please find the lunch planner monthly report attached, for the month of {month_name}"
        ),
        attachment: Attachment {
            file_name: "report.xlsx".to_owned(),
            content_type: "application/vnd.ms-excel".to_owned(),
            bytes: workbook,
        },
    })
}

/// `String.trim()`: every char up to U+0020 (not the no-break space).
fn java_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c <= ' ')
}

/// Splits at `,` and `;` outside double quotes.
fn items(list: &str) -> Vec<&str> {
    let (mut out, mut start, mut quoted, mut escaped) = (Vec::new(), 0, false, false);
    for (i, c) in list.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            ',' | ';' if !quoted => {
                out.push(&list[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&list[start..]);
    out
}

/// The first word of an item, a quoted part being one piece (`"a b"@x.y`).
fn first_word(item: &str) -> &str {
    let mut quoted = false;
    for (i, c) in item.char_indices() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_ascii_whitespace() && !quoted => return &item[..i],
            _ => {}
        }
    }
    item
}

/// The address an item stands for: the text of one `<...>` pair (a display name before or after
/// it is dropped); an item with other angle brackets is taken whole (and then refused); else its
/// first word (a name or a comment after it is dropped).
fn address_of(item: &str) -> &str {
    let lt = item.matches('<').count();
    let gt = item.matches('>').count();
    if lt == 1 && gt == 1 {
        if let (Some(a), Some(b)) = (item.find('<'), item.find('>'))
            && a < b
        {
            return java_trim(&item[a + 1..b]);
        }
        return item;
    }
    if lt + gt > 0 {
        return item;
    }
    first_word(item)
}

fn is_atext(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || "!#$%&'*+/=?^_`{|}~-".contains(c)
        || !c.is_ascii() && !c.is_control()
}

fn valid_local(local: &str) -> bool {
    if let Some(inner) = local.strip_prefix('"').and_then(|l| l.strip_suffix('"')) {
        return !inner.is_empty()
            && !inner.contains(['"', '\\'])
            && !inner.chars().any(char::is_control);
    }
    !local.is_empty()
        && local
            .split('.')
            .all(|p| !p.is_empty() && p.chars().all(is_atext))
}

fn valid_domain(domain: &str) -> bool {
    let labels: Vec<&str> = domain.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.chars().all(|c| {
                    c.is_ascii_alphanumeric() || c == '-' || (!c.is_ascii() && !c.is_control())
                })
        })
        && !labels
            .last()
            .is_some_and(|l| l.chars().all(|c| c.is_ascii_digit()))
}

/// An address as the legacy's validator accepts it: a dot-atom or quoted local part, `@`, a domain
/// of at least two labels (letters, digits, hyphens inside, no all-digit last label), no domain
/// literal. Non-ASCII letters are accepted on both sides.
fn valid_address(address: &str) -> bool {
    address
        .rsplit_once('@')
        .is_some_and(|(local, domain)| valid_local(local) && valid_domain(domain))
}

/// `emailAddressList` of the legacy's `RecipientsBuilder` and the validation of the mailer: the
/// list is split at `,` and `;`, each item trimmed (empty ones skipped) and reduced to its address;
/// one invalid address fails the whole list (`Invalid TO address: <it>`), an empty configuration
/// fails (`emailAddressList is required`), a list without any address too (`Email is not valid:
/// missing recipients`). Duplicates are kept.
pub fn parse_recipients(list: &str) -> Result<Vec<String>, MailError> {
    if list.is_empty() {
        return Err(MailError("emailAddressList is required".into()));
    }
    let mut out = Vec::new();
    for item in items(list) {
        let item = java_trim(item);
        if item.is_empty() {
            continue;
        }
        let address = address_of(item);
        if !valid_address(address) {
            return Err(MailError(format!("Invalid TO address: {address}")));
        }
        out.push(address.to_owned());
    }
    if out.is_empty() {
        return Err(MailError("Email is not valid: missing recipients".into()));
    }
    Ok(out)
}

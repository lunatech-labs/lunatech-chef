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

/// The byte index of the `"` that closes the quote opened at `open` (a backslash escapes the next
/// char); `None` when it is never closed: the legacy then reads the quote as an ordinary char.
fn quote_end(s: &str, open: usize) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in s[open + 1..].char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return Some(open + 1 + i),
            _ => {}
        }
    }
    None
}

/// The chars of `s` that are not inside a closed quoted string (the quotes included).
fn unquoted(s: &str) -> Vec<(usize, char)> {
    let (mut out, mut skip_to) = (Vec::new(), None);
    for (i, c) in s.char_indices() {
        if skip_to.is_some_and(|end| i <= end) {
            continue;
        }
        skip_to = None;
        if c == '"'
            && let Some(end) = quote_end(s, i)
        {
            skip_to = Some(end);
            continue;
        }
        out.push((i, c));
    }
    out
}

/// Splits at `,` and `;` outside closed double quotes.
fn items(list: &str) -> Vec<&str> {
    let (mut out, mut start) = (Vec::new(), 0);
    for (i, c) in unquoted(list) {
        if c == ',' || c == ';' {
            out.push(&list[start..i]);
            start = i + 1;
        }
    }
    out.push(&list[start..]);
    out
}

/// The byte index after the comment that opens at `open` (comments nest); `None` when unclosed.
fn comment_end(s: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in s[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(open + i + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// The first word of an item: leading comments and white space are skipped, then up to the next
/// white space or comment outside quotes (`a(comment)@x.y` is `a`, `(c)a@x.y` is `a@x.y`).
fn first_word(item: &str) -> &str {
    let mut start = 0;
    loop {
        let rest = &item[start..];
        let trimmed = rest.trim_start_matches(|c: char| c.is_ascii_whitespace());
        start += rest.len() - trimmed.len();
        match trimmed.starts_with('(').then(|| comment_end(item, start)) {
            Some(Some(end)) => start = end,
            Some(None) => return item,
            None => break,
        }
    }
    let word = &item[start..];
    let end = unquoted(word)
        .into_iter()
        .find(|(_, c)| c.is_ascii_whitespace() || *c == '(')
        .map_or(word.len(), |(i, _)| i);
    if end == 0 { item } else { &word[..end] }
}

/// The address an item stands for: the text of one `<...>` pair outside quotes (a display name
/// before or after it is dropped); an item with other angle brackets, or a `:` (a group, a route),
/// is taken whole (and then refused); else its first word (a name or a comment around it is dropped).
fn address_of(item: &str) -> &str {
    let outside = unquoted(item);
    let at = |ch| {
        outside
            .iter()
            .filter(|(_, c)| *c == ch)
            .map(|(i, _)| *i)
            .collect::<Vec<_>>()
    };
    let (lt, gt) = (at('<'), at('>'));
    if let ([a], [b]) = (&lt[..], &gt[..]) {
        return if a < b {
            java_trim(&item[a + 1..*b])
        } else {
            item
        };
    }
    if !lt.is_empty() || !gt.is_empty() || !at(':').is_empty() {
        return item;
    }
    first_word(item)
}

fn is_atext(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || "!#$%&'*+/=?^_`{|}~-".contains(c)
        || !c.is_ascii() && !c.is_control()
}

/// `"..."` with `\x` pairs inside, no bare quote, no control char.
fn valid_quoted(part: &str) -> bool {
    let Some(inner) = part.strip_prefix('"').and_then(|p| p.strip_suffix('"')) else {
        return false;
    };
    let mut chars = inner.chars();
    let mut any = false;
    while let Some(c) = chars.next() {
        any = true;
        match c {
            '\\' if chars.next().is_none_or(char::is_control) => return false,
            '"' => return false,
            c if c.is_control() => return false,
            _ => {}
        }
    }
    any && quote_end(part, 0) == Some(part.len() - 1)
}

/// The local part: dot-separated atoms or quoted strings, at most 64 chars.
fn valid_local(local: &str) -> bool {
    if local.chars().count() > 64 {
        return false;
    }
    let (mut parts, mut start) = (Vec::new(), 0);
    for (i, c) in unquoted(local) {
        if c == '.' {
            parts.push(&local[start..i]);
            start = i + 1;
        }
    }
    parts.push(&local[start..]);
    parts
        .iter()
        .all(|p| !p.is_empty() && (valid_quoted(p) || p.chars().all(is_atext)))
}

fn valid_domain(domain: &str) -> bool {
    let labels: Vec<&str> = domain.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|l| {
            !l.is_empty()
                && l.chars().count() <= 63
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

/// An address as the legacy's validator accepts it: a local part of dot-separated atoms or quoted
/// strings (64 chars at most), `@`, a domain of at least two labels (63 chars at most, letters,
/// digits, hyphens inside, no all-digit last label), no domain literal. Non-ASCII letters are
/// accepted on both sides.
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

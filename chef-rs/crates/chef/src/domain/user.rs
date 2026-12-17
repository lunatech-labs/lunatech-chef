//! The `users` row (`mig/V7`, `V10`, `V11`, `V12`; `domain/User.kt`).

use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub uuid: Uuid,
    pub name: String,
    pub email_address: String,
    /// Nullable in the schema and in the legacy type (`User.officeUuid: UUID?`).
    pub office_uuid: Option<Uuid>,
    pub opt_out_lunches: bool,
    pub is_inactive: bool,
    pub is_deleted: bool,
}

/// `getUserNameFromEmail` (`UsersService.kt:165-170`): the part before the first `@`, split on
/// `.` (empty parts kept), each part with its first character titlecased **as Kotlin does**, the
/// parts joined with a space. Kotlin's `replaceFirstChar { if (it.isLowerCase()) it.titlecase(
/// Locale.getDefault()) else it.toString() }` works on the first UTF-16 code unit, so a
/// supplementary letter is never changed; the locale of the golden is `en_NL` (no Turkish rules).
/// Checked against the legacy function itself in `tests/user_names.rs`.
pub fn name_from_email(email: &str) -> String {
    let local = email.split('@').next().unwrap_or("");
    local
        .split('.')
        .map(titlecase_first)
        .collect::<Vec<_>>()
        .join(" ")
}

fn titlecase_first(part: &str) -> String {
    let mut chars = part.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => format!("{}{}", kotlin_titlecase(first), chars.as_str()),
    }
}

/// `Char.titlecase(locale)` for a character that `isLowerCase()` (else it is left alone).
fn kotlin_titlecase(c: char) -> String {
    if c.len_utf16() != 1 || !c.is_lowercase() {
        return c.to_string();
    }
    let upper: String = c.to_uppercase().collect();
    let mut letters = upper.chars();
    let (Some(head), Some(tail)) = (letters.next(), letters.next()) else {
        // one letter: `Character.toTitleCase`, which is the uppercase except for the digraphs
        // (`ǆ` gives `ǅ`) and Georgian Mkhedruli, whose uppercase (Mtavruli) is not its titlecase
        return match c {
            '\u{1C6}' => '\u{1C5}'.to_string(),
            '\u{1C9}' => '\u{1C8}'.to_string(),
            '\u{1CC}' => '\u{1CB}'.to_string(),
            '\u{1F3}' => '\u{1F2}'.to_string(),
            '\u{10D0}'..='\u{10FA}' | '\u{10FD}'..='\u{10FF}' => c.to_string(),
            _ => upper,
        };
    };
    // several letters (`ß` gives `SS`): the first stays upper case and the rest goes lower case,
    // except `ŉ`, which keeps its full uppercase
    if c == '\u{149}' {
        return upper;
    }
    let rest: String = format!("{tail}{}", letters.as_str()).to_lowercase();
    format!("{head}{rest}")
}

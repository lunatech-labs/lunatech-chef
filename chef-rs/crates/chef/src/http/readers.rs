//! Field readers with Jackson 2.23's coercions (U-00d2a: `String`; U-00d2b: the others), proven by
//! the JVM oracle. Each returns `Ok(None)` for a JSON `null`, so the type's decoder applies the
//! Kotlin module's null and default rules.

use uuid::Uuid;

use super::body::BodyError;
use super::decode::{kotlin_to_int, local_date_parse};
use super::json::Json;
use crate::domain::dates::JavaLocalDate;

fn mismatch(what: &str) -> BodyError {
    BodyError::Convert(format!("Cannot deserialize value of type `{what}`"))
}

/// `StringDeserializer` (`StdDeserializer.java:1605-1669`): a string as is (no trim); a number's
/// source text; `true`/`false` as text; an object or an array is an error.
pub fn read_string(v: &Json) -> Result<Option<String>, BodyError> {
    match v {
        Json::Null => Ok(None),
        Json::String(s) => Ok(Some(s.clone())),
        Json::Number(text) => Ok(Some(text.clone())),
        Json::Bool(b) => Ok(Some(b.to_string())),
        Json::Array(_) | Json::Object(_) => Err(mismatch("java.lang.String")),
    }
}

/// Java `String.trim()`: every character up to U+0020 off both ends.
fn java_trim(s: &str) -> &str {
    s.trim_matches(|c: char| c <= ' ')
}

/// Jackson's "blank": empty, or only characters up to U+0020 (`StdDeserializer.java:1696`).
fn is_blank(s: &str) -> bool {
    s.chars().all(|c| c <= ' ')
}

/// An integer token (no fraction, no exponent), as the tokenizer keeps its text.
fn is_integer_token(text: &str) -> bool {
    !text.contains(['.', 'e', 'E'])
}

fn bad(what: &str, text: &str) -> BodyError {
    BodyError::Convert(format!(
        "Cannot deserialize value of type `{what}` from \"{text}\""
    ))
}

/// Primitive `boolean` (`StdDeserializer._parseBooleanPrimitive`): a JSON `null` is `false`; an
/// integer token is `!= 0`; a float token is an error; a blank string is `false`; otherwise the
/// trimmed text must be `true`/`True`/`TRUE`, `false`/`False`/`FALSE`, or `"null"` (`false`).
pub fn read_boolean(v: &Json) -> Result<bool, BodyError> {
    match v {
        Json::Null => Ok(false),
        Json::Bool(b) => Ok(*b),
        Json::Number(text) if is_integer_token(text) => {
            Ok(text.bytes().any(|b| matches!(b, b'1'..=b'9')))
        }
        Json::String(s) => {
            if is_blank(s) {
                return Ok(false);
            }
            match java_trim(s) {
                "true" | "True" | "TRUE" => Ok(true),
                "false" | "False" | "FALSE" | "null" => Ok(false),
                t => Err(bad("boolean", t)),
            }
        }
        Json::Number(_) | Json::Array(_) | Json::Object(_) => Err(mismatch("boolean")),
    }
}

/// Primitive `int` (`StdDeserializer._parseIntPrimitive`): a JSON `null` is `0`; an integer token
/// must fit in i32; a float token is read as f64, must lie in [-2147483648.0, 2147483647.0] and is
/// truncated; a blank string is `0`; otherwise the trimmed text is `"null"` (`0`) or goes through
/// `Integer.parseInt` (Unicode digits, a sign); a text longer than 1000 units is an error.
pub fn read_int(v: &Json) -> Result<i32, BodyError> {
    match v {
        Json::Null => Ok(0),
        Json::Number(text) if is_integer_token(text) => {
            text.parse::<i32>().map_err(|_| bad("int", text))
        }
        Json::Number(text) => {
            let d: f64 = text.parse().map_err(|_| bad("int", text))?;
            if (-2_147_483_648.0..=2_147_483_647.0).contains(&d) {
                Ok(d as i32)
            } else {
                Err(bad("int", text))
            }
        }
        Json::String(s) => {
            if is_blank(s) {
                return Ok(0);
            }
            match java_trim(s) {
                "null" => Ok(0),
                // `validateIntegerLength` before the parse (`StdDeserializer.java:814-821`)
                t if t.encode_utf16().count() > 1000 => Err(bad("int", "(too long)")),
                t => kotlin_to_int(t).map_err(|_| bad("int", t)),
            }
        }
        Json::Bool(_) | Json::Array(_) | Json::Object(_) => Err(mismatch("int")),
    }
}

/// `java.util.UUID` (`FromStringDeserializer` with `UUIDDeserializer`): the value as text (a
/// number's text, `true`/`false`); `""` is `null`; a trimmed text that is empty is `null`;
/// then [`jackson_uuid`].
pub fn read_uuid(v: &Json) -> Result<Option<Uuid>, BodyError> {
    let text = match v {
        Json::Null => return Ok(None),
        Json::String(s) => s.as_str(),
        Json::Number(text) => text.as_str(),
        Json::Bool(true) => "true",
        Json::Bool(false) => "false",
        Json::Array(_) | Json::Object(_) => return Err(mismatch("java.util.UUID")),
    };
    let trimmed = java_trim(text);
    if trimmed.is_empty() {
        return Ok(None);
    }
    jackson_uuid(trimmed)
        .map(Some)
        .ok_or_else(|| bad("java.util.UUID", trimmed))
}

/// `UUIDDeserializer._deserialize`: 36 UTF-16 units with dashes at 8, 13, 18 and 23 and ASCII
/// hex elsewhere; 24 units: URL-safe characters converted, then MIME base64 with padding; 22
/// units: base64url without padding; the bytes must be 16.
pub fn jackson_uuid(text: &str) -> Option<Uuid> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let bytes = match units.len() {
        36 => {
            if [8, 13, 18, 23].iter().any(|&i| units[i] != u16::from(b'-')) {
                return None;
            }
            let hex: Vec<u8> = units
                .iter()
                .enumerate()
                .filter(|(i, _)| ![8, 13, 18, 23].contains(i))
                .map(|(_, &u)| {
                    u8::try_from(u)
                        .ok()
                        .and_then(|b| char::from(b).to_digit(16))
                        .map(|d| d as u8)
                })
                .collect::<Option<_>>()?;
            hex.chunks(2).map(|p| p[0] << 4 | p[1]).collect()
        }
        24 => base64_decode(&units, true)?,
        22 => base64_decode(&units, false)?,
        _ => return None,
    };
    let bytes: [u8; 16] = bytes.try_into().ok()?;
    Some(Uuid::from_bytes(bytes))
}

/// The value of a base64 character, URL-safe `-`/`_` included (Jackson converts them to `+`/`/`
/// for the 24-unit form, and `+`/`/` to `-`/`_` for the 22-unit form, so both alphabets agree).
fn b64_value(u: u16) -> Option<u32> {
    let c = char::from(u8::try_from(u).ok()?);
    Some(match c {
        'A'..='Z' => c as u32 - 'A' as u32,
        'a'..='z' => c as u32 - 'a' as u32 + 26,
        '0'..='9' => c as u32 - '0' as u32 + 52,
        '+' | '-' => 62,
        '/' | '_' => 63,
        _ => return None,
    })
}

/// `Base64Variant.decode` (`Base64Variant.java:694-787`): characters up to U+0020 are skipped
/// before each 4-character group only; trailing bits are dropped; with `padded` (MIME) a group
/// must be complete and `=` may end it, also in the middle of the text; without it (base64url)
/// `=` is invalid and a group may end after 2 or 3 characters at the end of the text.
fn base64_decode(units: &[u16], padded: bool) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut i = 0;
    let next = |i: &mut usize| -> Option<u16> {
        let u = *units.get(*i)?;
        *i += 1;
        Some(u)
    };
    loop {
        while units.get(i).is_some_and(|&u| u <= 0x20) {
            i += 1;
        }
        let Some(c0) = next(&mut i) else {
            return Some(out);
        };
        let mut data = b64_value(c0)?;
        data = (data << 6) | b64_value(next(&mut i)?)?;
        let Some(c2) = next(&mut i) else {
            if padded {
                return None;
            }
            out.push((data >> 4) as u8);
            return Some(out);
        };
        let Some(v2) = b64_value(c2) else {
            if !padded || c2 != u16::from(b'=') || next(&mut i)? != u16::from(b'=') {
                return None;
            }
            out.push((data >> 4) as u8);
            continue;
        };
        data = (data << 6) | v2;
        let Some(c3) = next(&mut i) else {
            if padded {
                return None;
            }
            out.extend_from_slice(&((data >> 2) as u16).to_be_bytes());
            return Some(out);
        };
        let Some(v3) = b64_value(c3) else {
            if !padded || c3 != u16::from(b'=') {
                return None;
            }
            out.extend_from_slice(&((data >> 2) as u16).to_be_bytes());
            continue;
        };
        data = (data << 6) | v3;
        out.extend_from_slice(&data.to_be_bytes()[1..]);
    }
}

/// `java.time.LocalDate` (jsr310 `LocalDateDeserializer.java:128-227`, default formatter):
/// - a string: Java-trimmed, empty is `null`; longer than 10 with `T` at index 10: one trailing
///   `Z` stripped, then `ISO_LOCAL_DATE_TIME`; otherwise `ISO_LOCAL_DATE`;
/// - an integer token: `ofEpochDay`; a float token is an error;
/// - an array: `[]` is `null`; `[y,m,d]` with an integer year, a month or day that is not an
///   integer reading as -1 (invalid), exactly three elements, then `LocalDate.of`.
pub fn read_local_date(v: &Json) -> Result<Option<JavaLocalDate>, BodyError> {
    match v {
        Json::Null => Ok(None),
        Json::String(s) => {
            let t = java_trim(s);
            if t.is_empty() {
                return Ok(None);
            }
            // Java `length() > 10 && charAt(10) == 'T'`: UTF-16 units
            let date = if t.encode_utf16().count() > 10
                && t.encode_utf16().nth(10) == Some(u16::from(b'T'))
            {
                let t = t.strip_suffix('Z').unwrap_or(t);
                local_date_time(t)
            } else {
                local_date_parse(t).ok()
            };
            date.map(Some).ok_or_else(|| bad("java.time.LocalDate", t))
        }
        Json::Number(text) if is_integer_token(text) => text
            .parse::<i64>()
            .ok()
            .and_then(JavaLocalDate::of_epoch_day)
            .map(Some)
            .ok_or_else(|| bad("java.time.LocalDate", text)),
        Json::Array(items) => {
            let Some(first) = items.first() else {
                return Ok(None);
            };
            let int = |v: Option<&Json>| -> Result<i64, BodyError> {
                match v {
                    Some(Json::Number(t)) if is_integer_token(t) => {
                        t.parse::<i32>().map(i64::from).map_err(|_| bad("int", t))
                    }
                    _ => Ok(-1),
                }
            };
            if !matches!(first, Json::Number(t) if is_integer_token(t)) {
                return Err(mismatch("java.time.LocalDate"));
            }
            let (year, month, day) = (int(Some(first))?, int(items.get(1))?, int(items.get(2))?);
            if items.len() != 3 {
                return Err(mismatch("java.time.LocalDate"));
            }
            JavaLocalDate::of(year, month, day)
                .map(Some)
                .ok_or_else(|| bad("java.time.LocalDate", "array"))
        }
        Json::Bool(_) | Json::Number(_) | Json::Object(_) => Err(mismatch("java.time.LocalDate")),
    }
}

/// `LocalDate.parse(text, ISO_LOCAL_DATE_TIME)`, STRICT: `yyyy-MM-dd` then `T`, then `HH:mm`,
/// optionally `:ss`, optionally `.` and 0 to 9 fraction digits; hours 00-23, minutes and seconds
/// 00-59. Only the date is kept.
fn local_date_time(t: &str) -> Option<JavaLocalDate> {
    let (date, time) = t.split_at_checked(10)?;
    let date = local_date_parse(date).ok()?;
    let time = time.strip_prefix('T')?.as_bytes();
    let two = |b: &[u8], max: u8| -> Option<()> {
        let [a, c] = b else { return None };
        (a.is_ascii_digit() && c.is_ascii_digit() && (a - b'0') * 10 + (c - b'0') <= max)
            .then_some(())
    };
    two(time.get(0..2)?, 23)?;
    if time.get(2) != Some(&b':') {
        return None;
    }
    two(time.get(3..5)?, 59)?;
    let rest = &time[5..];
    if rest.is_empty() {
        return Some(date);
    }
    let rest = rest.strip_prefix(b":")?;
    two(rest.get(0..2)?, 59)?;
    let rest = &rest[2..];
    if rest.is_empty() {
        return Some(date);
    }
    let fraction = rest.strip_prefix(b".")?;
    (fraction.len() <= 9 && fraction.iter().all(u8::is_ascii_digit)).then_some(date)
}

/// `List<UUID>` (`CollectionDeserializer`): an array, each element read as a UUID (`null`, `""`
/// or a blank text is a `null` element); anything else, a string included, is an error.
pub fn read_uuid_list(v: &Json) -> Result<Option<Vec<Option<Uuid>>>, BodyError> {
    match v {
        Json::Null => Ok(None),
        Json::Array(items) => items
            .iter()
            .map(read_uuid)
            .collect::<Result<_, _>>()
            .map(Some),
        _ => Err(mismatch("java.util.List<java.util.UUID>")),
    }
}

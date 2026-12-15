//! The legacy's scalar input rules (U-00d1), reproduced from the JDK 25 and Netty 4.2.20 sources of
//! the legacy classpath and proven against the JVM oracle (`tests/fixtures/jvm/jvm-oracle.json`)
//! and `golden/DECODE`. Java strings are UTF-16: lengths and characters here are UTF-16 code units.
//! Errors become a 400 in the routes; their texts are masked by `parity.md`.

use std::sync::Arc;

use axum::extract::{FromRequestParts, MatchedPath, Request};
use axum::http::StatusCode;
use axum::http::request::Parts;
use axum::middleware::Next;
use axum::response::Response;
use chrono::NaiveDate;
use uuid::Uuid;

use super::errors::text;

/// Any input the legacy rejects at this level (a 400 in the routes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeError(pub String);

/// `Character.digit(char, 36)` for every UTF-16 code unit: `(first, last, value of first)` runs,
/// generated from JDK 25 (Unicode decimal digits, Latin and full-width Latin letters).
const DIGITS: [(u16, u16, u32); 41] = [
    (0x0030, 0x0039, 0),
    (0x0041, 0x005A, 10),
    (0x0061, 0x007A, 10),
    (0x0660, 0x0669, 0),
    (0x06F0, 0x06F9, 0),
    (0x07C0, 0x07C9, 0),
    (0x0966, 0x096F, 0),
    (0x09E6, 0x09EF, 0),
    (0x0A66, 0x0A6F, 0),
    (0x0AE6, 0x0AEF, 0),
    (0x0B66, 0x0B6F, 0),
    (0x0BE6, 0x0BEF, 0),
    (0x0C66, 0x0C6F, 0),
    (0x0CE6, 0x0CEF, 0),
    (0x0D66, 0x0D6F, 0),
    (0x0DE6, 0x0DEF, 0),
    (0x0E50, 0x0E59, 0),
    (0x0ED0, 0x0ED9, 0),
    (0x0F20, 0x0F29, 0),
    (0x1040, 0x1049, 0),
    (0x1090, 0x1099, 0),
    (0x17E0, 0x17E9, 0),
    (0x1810, 0x1819, 0),
    (0x1946, 0x194F, 0),
    (0x19D0, 0x19D9, 0),
    (0x1A80, 0x1A89, 0),
    (0x1A90, 0x1A99, 0),
    (0x1B50, 0x1B59, 0),
    (0x1BB0, 0x1BB9, 0),
    (0x1C40, 0x1C49, 0),
    (0x1C50, 0x1C59, 0),
    (0xA620, 0xA629, 0),
    (0xA8D0, 0xA8D9, 0),
    (0xA900, 0xA909, 0),
    (0xA9D0, 0xA9D9, 0),
    (0xA9F0, 0xA9F9, 0),
    (0xAA50, 0xAA59, 0),
    (0xABF0, 0xABF9, 0),
    (0xFF10, 0xFF19, 0),
    (0xFF21, 0xFF3A, 10),
    (0xFF41, 0xFF5A, 10),
];

/// `Character.digit(ch, radix)`.
pub fn java_digit(unit: u16, radix: u32) -> Option<u32> {
    DIGITS
        .iter()
        .find(|(a, b, _)| (*a..=*b).contains(&unit))
        .map(|(a, _, v)| v + u32::from(unit - a))
        .filter(|v| *v < radix)
}

/// `Long.parseLong(s, begin, end, radix)` (JDK 25 `Long.java:624`): optional sign, digits by
/// `Character.digit`, the i64 range; `None` where Java throws `NumberFormatException`.
fn parse_long(s: &[u16], radix: u32) -> Option<i64> {
    let (&first, rest) = s.split_first()?;
    let negative = first == u16::from(b'-');
    let signed = negative || first == u16::from(b'+');
    let digits = if signed { rest } else { s };
    if digits.is_empty() {
        return None;
    }
    let mut value: i128 = 0;
    for &u in digits {
        value = value * i128::from(radix) + i128::from(java_digit(u, radix)?);
        if value > i128::from(i64::MAX) + 1 {
            return None;
        }
    }
    let value = if negative { -value } else { value };
    i64::try_from(value).ok()
}

/// `Integer.parseInt(s)` = Kotlin `String.toInt()` (JDK 25 `Integer.java:518`).
pub fn kotlin_to_int(s: &str) -> Result<i32, DecodeError> {
    let units: Vec<u16> = s.encode_utf16().collect();
    parse_long(&units, 10)
        .and_then(|v| i32::try_from(v).ok())
        .ok_or_else(|| DecodeError(format!("For input string: \"{s}\"")))
}

fn ascii_nibble(u: u16) -> Option<i64> {
    match u {
        0x30..=0x39 => Some(i64::from(u - 0x30)),
        0x41..=0x46 => Some(i64::from(u - 0x41 + 10)),
        0x61..=0x66 => Some(i64::from(u - 0x61 + 10)),
        _ => None,
    }
}

/// JDK 25 `UUID.fromString`: the fast path (36 units, dashes at 8/13/18/23, ASCII hex only),
/// otherwise `fromString1` (at most 36 units, exactly five segments, `Long.parseLong` radix 16,
/// masked to 32/16/16/16/48 bits).
pub fn uuid_from_string(s: &str) -> Result<Uuid, DecodeError> {
    let u: Vec<u16> = s.encode_utf16().collect();
    let err = || DecodeError(format!("Invalid UUID string: {s}"));
    let dash = u16::from(b'-');
    if u.len() == 36 && [8, 13, 18, 23].iter().all(|&i| u[i] == dash) {
        let hex: Option<Vec<i64>> = u
            .iter()
            .enumerate()
            .filter(|(i, _)| ![8, 13, 18, 23].contains(i))
            .map(|(_, &c)| ascii_nibble(c))
            .collect();
        if let Some(n) = hex {
            let v = n.iter().fold(0u128, |acc, d| (acc << 4) | *d as u128);
            return Ok(Uuid::from_u128(v));
        }
    }
    if u.len() > 36 {
        return Err(DecodeError("UUID string too large".into()));
    }
    let dashes: Vec<usize> = u
        .iter()
        .enumerate()
        .filter(|(_, c)| **c == dash)
        .map(|(i, _)| i)
        .collect();
    // dash4 present and no dash5; `indexOf` finds the dashes left to right
    if dashes.len() != 4 {
        return Err(err());
    }
    let seg = |a: usize, b: usize| parse_long(&u[a..b], 16).ok_or_else(err);
    let (d1, d2, d3, d4) = (dashes[0], dashes[1], dashes[2], dashes[3]);
    let msb = ((seg(0, d1)? & 0xffff_ffff) << 32)
        | ((seg(d1 + 1, d2)? & 0xffff) << 16)
        | (seg(d2 + 1, d3)? & 0xffff);
    let lsb = ((seg(d3 + 1, d4)? & 0xffff) << 48) | (seg(d4 + 1, u.len())? & 0xffff_ffff_ffff);
    Ok(Uuid::from_u64_pair(
        msb.cast_unsigned(),
        lsb.cast_unsigned(),
    ))
}

/// `String?.toUUIDOrNull()` (`RouteUtils.kt:8`).
pub fn to_uuid_or_null(s: Option<&str>) -> Option<Uuid> {
    uuid_from_string(s?).ok()
}

/// A `java.time.LocalDate`: years ±999,999,999, beyond what chrono holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct JavaLocalDate {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl JavaLocalDate {
    pub fn to_naive(self) -> Option<NaiveDate> {
        NaiveDate::from_ymd_opt(self.year, self.month, self.day)
    }
}

impl std::fmt::Display for JavaLocalDate {
    /// `LocalDate.toString`: 4-digit years padded; a `+` above 9999; a `-` below zero.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let y = self.year;
        if y.unsigned_abs() < 1000 {
            if y < 0 {
                write!(f, "-{:04}", y.unsigned_abs())?;
            } else {
                write!(f, "{y:04}")?;
            }
        } else if y > 9999 {
            write!(f, "+{y}")?;
        } else {
            write!(f, "{y}")?;
        }
        write!(f, "-{:02}-{:02}", self.month, self.day)
    }
}

fn is_leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

/// `LocalDate.parse(s)` with `ISO_LOCAL_DATE` (strict): ASCII digits; the year has 4 digits
/// without a sign, more than 4 only with a sign (`+` or `-`), `-` also allowed with 4; at most
/// ±999,999,999; `MM` and `dd` in 2 digits; a real (proleptic Gregorian) date.
pub fn local_date_parse(s: &str) -> Result<JavaLocalDate, DecodeError> {
    let err = || DecodeError(format!("Text '{s}' could not be parsed at index 0"));
    let b = s.as_bytes();
    let (sign, rest) = match b.first() {
        Some(b'+') => (1i64, &b[1..]),
        Some(b'-') => (-1i64, &b[1..]),
        _ => (0, b),
    };
    let year_len = rest.iter().take_while(|c| c.is_ascii_digit()).count();
    let tail = &rest[year_len..];
    let year_ok = match sign {
        0 => year_len == 4,
        1 => (5..=10).contains(&year_len),
        _ => (4..=10).contains(&year_len),
    };
    if !year_ok || tail.len() != 6 || tail[0] != b'-' || tail[3] != b'-' {
        return Err(err());
    }
    if !tail[1..3].iter().chain(&tail[4..6]).all(u8::is_ascii_digit) {
        return Err(err());
    }
    let num = |d: &[u8]| d.iter().fold(0i64, |a, c| a * 10 + i64::from(c - b'0'));
    let year = num(&rest[..year_len]) * if sign < 0 { -1 } else { 1 };
    let (month, day) = (num(&tail[1..3]), num(&tail[4..6]));
    // strict ISO: "-0000" is "minus zero not allowed" (`NumberPrinterParser`, SignStyle.EXCEEDS_PAD)
    if (sign < 0 && year == 0) || year.abs() > 999_999_999 || !(1..=12).contains(&month) {
        return Err(err());
    }
    let days = match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if !(1..=days).contains(&day) {
        return Err(err());
    }
    Ok(JavaLocalDate {
        year: year as i32,
        month: month as u32,
        day: day as u32,
    })
}

/// `new String(bytes, UTF_8)` (JDK 25 `String.decodeUTF8_UTF16` with replacement).
pub fn java_utf8_lossy(src: &[u8]) -> String {
    let mut out: Vec<u16> = Vec::with_capacity(src.len());
    const REPL: u16 = 0xFFFD;
    let not_cont = |b: u8| b & 0xc0 != 0x80;
    let (mut sp, sl) = (0usize, src.len());
    while sp < sl {
        let b1 = src[sp];
        sp += 1;
        if b1 < 0x80 {
            out.push(u16::from(b1));
        } else if b1 >> 5 == 0b110 && b1 & 0x1e != 0 {
            if sp < sl {
                let b2 = src[sp];
                if not_cont(b2) {
                    out.push(REPL);
                } else {
                    sp += 1;
                    out.push((u16::from(b1 & 0x1f) << 6) | u16::from(b2 & 0x3f));
                }
                continue;
            }
            out.push(REPL);
            break;
        } else if b1 >> 4 == 0b1110 {
            if sp + 1 < sl {
                let (b2, b3) = (src[sp], src[sp + 1]);
                sp += 2;
                let malformed3 = (b1 == 0xe0 && b2 & 0xe0 == 0x80) || not_cont(b2) || not_cont(b3);
                if malformed3 {
                    out.push(REPL);
                    sp -= 3;
                    // malformed3: skip 1, or 2 when b2 is a continuation that fits b1
                    let skip = if (b1 == 0xe0 && b2 & 0xe0 == 0x80) || not_cont(b2) {
                        1
                    } else {
                        2
                    };
                    sp += skip;
                } else {
                    let c = (u16::from(b1 & 0x0f) << 12)
                        | (u16::from(b2 & 0x3f) << 6)
                        | u16::from(b3 & 0x3f);
                    out.push(if (0xD800..=0xDFFF).contains(&c) {
                        REPL
                    } else {
                        c
                    });
                }
                continue;
            }
            if sp < sl && ((b1 == 0xe0 && src[sp] & 0xe0 == 0x80) || not_cont(src[sp])) {
                out.push(REPL);
                continue;
            }
            out.push(REPL);
            break;
        } else if b1 >> 3 == 0b11110 {
            if sp + 2 < sl {
                let (b2, b3, b4) = (src[sp], src[sp + 1], src[sp + 2]);
                sp += 3;
                let uc = (u32::from(b1 & 0x07) << 18)
                    | (u32::from(b2 & 0x3f) << 12)
                    | (u32::from(b3 & 0x3f) << 6)
                    | u32::from(b4 & 0x3f);
                let malformed4 = not_cont(b2) || not_cont(b3) || not_cont(b4);
                if malformed4 || !(0x10000..=0x10FFFF).contains(&uc) {
                    out.push(REPL);
                    sp -= 4;
                    let skip = if b1 > 0xf4
                        || (b1 == 0xf0 && !(0x90..=0xbf).contains(&b2))
                        || (b1 == 0xf4 && b2 & 0xf0 != 0x80)
                        || not_cont(b2)
                    {
                        1
                    } else if not_cont(b3) {
                        2
                    } else {
                        3
                    };
                    sp += skip;
                } else {
                    let v = uc - 0x10000;
                    out.push(0xD800 | (v >> 10) as u16);
                    out.push(0xDC00 | (v & 0x3ff) as u16);
                }
                continue;
            }
            let malformed4_2 = |b1: u8, b2: u8| {
                (b1 == 0xf0 && !(0x90..=0xbf).contains(&b2))
                    || (b1 == 0xf4 && b2 & 0xf0 != 0x80)
                    || not_cont(b2)
            };
            if b1 > 0xf4 || (sp < sl && malformed4_2(b1, src[sp])) {
                out.push(REPL);
                continue;
            }
            sp += 1;
            out.push(REPL);
            if sp < sl && not_cont(src[sp]) {
                continue;
            }
            break;
        } else {
            out.push(REPL);
        }
    }
    String::from_utf16_lossy(&out)
}

fn hex_nibble(c: char) -> Option<u8> {
    c.to_digit(16).map(|d| d as u8)
}

/// Netty `decodeComponent(s, from, to, UTF-8, plusToSpace)`, and Ktor `decodeURLPart` (no `+`):
/// both turn runs of `%XX` into bytes decoded as UTF-8 with replacement, and fail on a bad or
/// unterminated escape (Ktor `Codecs.kt:255-266`).
fn decode_component(s: &[char], plus_to_space: bool) -> Result<String, DecodeError> {
    let bad = || DecodeError("Unable to decode query parameters".into());
    let mut out = String::new();
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        if c != '%' {
            out.push(if c == '+' && plus_to_space { ' ' } else { c });
            i += 1;
            continue;
        }
        let mut buf = Vec::new();
        while i < s.len() && s[i] == '%' {
            if i + 3 > s.len() {
                return Err(bad()); // unterminated escape sequence
            }
            let (h, l) = (
                hex_nibble(s[i + 1]).ok_or_else(bad)?,
                hex_nibble(s[i + 2]).ok_or_else(bad)?,
            );
            buf.push(h << 4 | l);
            i += 3;
        }
        out.push_str(&java_utf8_lossy(&buf));
    }
    Ok(out)
}

/// Ktor `String.decodeURLPart()` on a raw path or segment, whose non-ASCII bytes Netty read as
/// ISO-8859-1. `+` stays a `+`.
pub fn ktor_decode_url_part(raw: &str) -> Result<String, DecodeError> {
    let s: Vec<char> = raw.bytes().map(char::from).collect();
    decode_component(&s, false)
}

/// Netty's parameter map: names as written, values in order, insertion order kept.
pub type QueryMap = Vec<(String, Vec<String>)>;

/// Netty `QueryStringDecoder(uri, UTF-8, true, 1024, true).parameters()` on the raw query
/// (the part after `?`): `&` separates, `;` is a normal character, `#` stops, a leading `=` is
/// skipped, empty names are dropped, the first 1024 parameters are kept. Netty's request-line
/// decoder reads every raw byte as one ISO-8859-1 character, so raw (not percent-encoded)
/// non-ASCII bytes stay Latin-1 characters here too; only `%XX` runs are decoded as UTF-8.
pub fn decode_query(raw: &str) -> Result<QueryMap, DecodeError> {
    let s: Vec<char> = raw.bytes().map(char::from).collect();
    let mut params: QueryMap = Vec::new();
    let mut limit = 1024;
    let (mut name_start, mut value_start): (usize, Option<usize>) = (0, None);
    let add = |params: &mut QueryMap,
               ns: usize,
               vs: Option<usize>,
               end: usize|
     -> Result<bool, DecodeError> {
        if ns >= end {
            return Ok(false);
        }
        let vs = match vs {
            Some(v) if v > ns => v,
            _ => end + 1,
        };
        let name = decode_component(&s[ns..vs - 1], true)?;
        let value = if vs <= end {
            decode_component(&s[vs..end], true)?
        } else {
            String::new()
        };
        match params.iter_mut().find(|(n, _)| *n == name) {
            Some((_, values)) => values.push(value),
            None => params.push((name, vec![value])),
        }
        Ok(true)
    };
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            '=' => {
                if name_start == i {
                    name_start = i + 1;
                } else if value_start.is_none_or(|v| v < name_start) {
                    value_start = Some(i + 1);
                }
            }
            '&' => {
                if add(&mut params, name_start, value_start, i)? {
                    limit -= 1;
                    if limit == 0 {
                        return Ok(params);
                    }
                }
                name_start = i + 1;
            }
            '#' => break,
            _ => {}
        }
        i += 1;
    }
    add(&mut params, name_start, value_start, i)?;
    Ok(params)
}

/// Ktor `call.parameters` as the routes read it (`parameters[name]`, the first value): the query
/// values first, then the path parameters. Ktor's `appendMissing` also appends a path value under
/// an existing name when the value differs; `get` never sees it, and `getAll` is not reproduced.
/// Names match ignoring ASCII case only: Ktor's open-addressing map can also find some non-ASCII
/// spellings (`uuıd`), an accepted difference (`parity.md`, input boundary; DECODE 177-178).
#[derive(Debug, Clone, Default)]
pub struct Params {
    entries: Vec<(String, String)>,
}

impl Params {
    pub fn new(query: &QueryMap, path: &[(String, String)]) -> Params {
        let mut entries: Vec<(String, String)> = Vec::new();
        for (name, values) in query {
            entries.extend(values.iter().map(|v| (name.clone(), v.clone())));
        }
        for (name, value) in path {
            if !entries.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)) {
                entries.push((name.clone(), value.clone()));
            }
        }
        Params { entries }
    }

    /// `call.parameters[name]`.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// The query of the call, decoded once by [`reject_bad_query`] and read by [`LegacyParams`].
#[derive(Clone)]
struct DecodedQuery(Arc<QueryMap>);

/// A query that Netty cannot decode is a 400 `Unable to decode query parameters`, before
/// authentication, on every call that matches a route (golden DECODE 165, 169-171, 173, 176).
/// Ktor builds the routing call's `parameters` eagerly once a route resolved (`RoutingNode.kt:244`,
/// `RoutingRoot.kt:129`); a call that matches no route keeps its 404 or 405 (DECODE 172, 174,
/// 175). So this runs as a `route_layer`, inside CORS. The message is Ktor's
/// (`NettyApplicationRequest.kt:36-41`).
pub async fn reject_bad_query(mut req: Request, next: Next) -> Response {
    match decode_query(req.uri().query().unwrap_or("")) {
        Ok(map) => {
            req.extensions_mut().insert(DecodedQuery(Arc::new(map)));
            next.run(req).await
        }
        Err(e) => text(StatusCode::BAD_REQUEST, e.0),
    }
}

/// The path parameters of a matched route as Ktor sees them: the raw path split on `/` (a `%2F`
/// is no separator), each `{name}` segment decoded by [`ktor_decode_url_part`]. The routing edge
/// already rejected a path that does not decode (`http::edge`), so a failure here is skipped.
fn ktor_path_params(template: &str, raw_path: &str) -> Vec<(String, String)> {
    template
        .split('/')
        .zip(raw_path.split('/'))
        .filter_map(|(t, raw)| {
            let name = t.strip_prefix('{')?.strip_suffix('}')?;
            Some((name.to_owned(), ktor_decode_url_part(raw).ok()?))
        })
        .collect()
}

/// `call.parameters` for a handler: the query decoded by [`reject_bad_query`] plus the path
/// parameters of the matched route.
///
/// Routes read path values through this extractor only, never through axum's `Path`, which
/// percent-decodes differently (invalid UTF-8 is a rejection there, U+FFFD in Ktor).
pub struct LegacyParams(pub Params);

impl<S: Send + Sync> FromRequestParts<S> for LegacyParams {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Response> {
        let query = match parts.extensions.get::<DecodedQuery>() {
            Some(q) => Arc::clone(&q.0),
            // a route outside the layer: decode here, with the same answer
            None => Arc::new(
                decode_query(parts.uri.query().unwrap_or(""))
                    .map_err(|e| text(StatusCode::BAD_REQUEST, e.0))?,
            ),
        };
        let path = match parts.extensions.get::<MatchedPath>() {
            Some(m) => ktor_path_params(m.as_str(), parts.uri.path()),
            None => Vec::new(),
        };
        Ok(LegacyParams(Params::new(&query, &path)))
    }
}

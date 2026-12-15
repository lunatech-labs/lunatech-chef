//! The Ktor receive gate (U-00d2a): what `call.receive<T>()` does before Jackson reads the body
//! (`RequestConverter.kt:30-76`, `JacksonConverter.kt:95-129`), proven by the JVM oracle
//! (`ktor_content_type`, `charset_for_name`) and `golden/DECODE` 130-146, 166-168. Every failure
//! is a 400 in the routes; the texts are masked by `parity.md`.

use super::json::{Json, JsonError, Source, parse_root};

/// Why the gate refused a body. Each is a 400; the route chooses the shape (text, or JSON for
/// `POST /offices`, `Offices.kt:45` versus `:69`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BodyError {
    /// The Content-Type header does not parse (`BadContentTypeFormatException`).
    BadContentType(String),
    /// Not `application/json`, or a JSON `null` root (`CannotTransformContentToTypeException`).
    CannotTransform,
    /// The body does not parse or does not fit the type (Jackson, `JsonConvertException`).
    Convert(String),
}

impl BodyError {
    /// Ktor's message, for the 400 body (masked by `parity.md`).
    pub fn message(&self) -> String {
        match self {
            BodyError::BadContentType(header) => {
                format!("Illegal Content-Type header format: {header}")
            }
            BodyError::CannotTransform => {
                "Cannot transform this request's content to the requested type".into()
            }
            BodyError::Convert(why) => format!("Failed to convert request body: {why}"),
        }
    }
}

impl From<JsonError> for BodyError {
    fn from(e: JsonError) -> Self {
        BodyError::Convert(e.0)
    }
}

/// A parsed `Content-Type`, as Ktor's `ContentType.parse` gives it: type and subtype with their
/// case, and the parameters in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentType {
    pub type_: String,
    pub subtype: String,
    pub params: Vec<(String, String)>,
}

impl ContentType {
    /// `withoutParameters().match(ContentType.Application.Json)`.
    pub fn is_json(&self) -> bool {
        self.type_.eq_ignore_ascii_case("application") && self.subtype.eq_ignore_ascii_case("json")
    }

    /// `HeaderValueWithParameters.parameter(name)`: the first, names without case.
    pub fn parameter(&self, name: &str) -> Option<&str> {
        self.params
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// The charsets the new system reads (`parity.md`: UTF-8, US-ASCII and ISO-8859-1 with their
/// aliases); the UTF-16/32 names take Jackson's byte path as in the legacy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Charset {
    Utf8,
    UsAscii,
    Iso8859_1,
    Utf16,
    Utf16Be,
    Utf16Le,
    Utf32,
    Utf32Be,
    Utf32Le,
}

/// `Charset.forName` names and aliases (JDK 25 `Charset.aliases()`), compared without case.
const CHARSETS: [(Charset, &str, &[&str]); 9] = [
    (Charset::Utf8, "UTF-8", &["UTF8", "unicode-1-1-utf-8"]),
    (
        Charset::UsAscii,
        "US-ASCII",
        &[
            "646",
            "ANSI_X3.4-1968",
            "ANSI_X3.4-1986",
            "ASCII",
            "IBM367",
            "ISO646-US",
            "ISO_646.irv:1991",
            "ascii7",
            "cp367",
            "csASCII",
            "iso-ir-6",
            "iso_646.irv:1983",
            "us",
        ],
    ),
    (
        Charset::Iso8859_1,
        "ISO-8859-1",
        &[
            "819",
            "8859_1",
            "IBM-819",
            "IBM819",
            "ISO8859-1",
            "ISO8859_1",
            "ISO_8859-1",
            "ISO_8859-1:1987",
            "ISO_8859_1",
            "cp819",
            "csISOLatin1",
            "iso-ir-100",
            "l1",
            "latin1",
        ],
    ),
    (
        Charset::Utf16,
        "UTF-16",
        &["UTF_16", "UnicodeBig", "unicode", "utf16"],
    ),
    (
        Charset::Utf16Be,
        "UTF-16BE",
        &[
            "ISO-10646-UCS-2",
            "UTF_16BE",
            "UnicodeBigUnmarked",
            "X-UTF-16BE",
        ],
    ),
    (
        Charset::Utf16Le,
        "UTF-16LE",
        &["UTF_16LE", "UnicodeLittleUnmarked", "X-UTF-16LE"],
    ),
    (Charset::Utf32, "UTF-32", &["UTF32", "UTF_32"]),
    (Charset::Utf32Be, "UTF-32BE", &["UTF_32BE", "X-UTF-32BE"]),
    (Charset::Utf32Le, "UTF-32LE", &["UTF_32LE", "X-UTF-32LE"]),
];

impl Charset {
    /// `Charset.forName(name)` within the charsets above; `None` for an unknown or illegal name,
    /// and for a JDK charset outside the signed boundary (`windows-1252`, ...).
    pub fn for_name(name: &str) -> Option<Charset> {
        CHARSETS
            .iter()
            .find(|(_, canonical, aliases)| {
                canonical.eq_ignore_ascii_case(name)
                    || aliases.iter().any(|a| a.eq_ignore_ascii_case(name))
            })
            .map(|(c, _, _)| *c)
    }

    /// The canonical name (`Charset.name()`).
    pub fn name(self) -> &'static str {
        CHARSETS
            .iter()
            .find(|(c, _, _)| *c == self)
            .map_or("", |(_, n, _)| n)
    }

    /// The parser Jackson uses for this charset (`JacksonConverter.isUnicode`): the Unicode
    /// family and US-ASCII read the bytes; ISO-8859-1 reads a decoded string.
    pub fn source(self) -> Source {
        match self {
            Charset::Iso8859_1 => Source::Latin1,
            _ => Source::Bytes,
        }
    }
}

/// Kotlin `Char.isWhitespace` within ISO-8859-1 (header bytes are read as ISO-8859-1):
/// `Character.isWhitespace` or `isSpaceChar`, so NBSP is whitespace and U+0085 is not.
fn kotlin_ws(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | '\u{1c}'..='\u{1f}' | ' ' | '\u{a0}'
    )
}

/// Kotlin `String.trim()` on a slice of characters.
fn trim(s: &[char]) -> String {
    let start = s.iter().position(|&c| !kotlin_ws(c)).unwrap_or(s.len());
    let end = s
        .iter()
        .rposition(|&c| !kotlin_ws(c))
        .map_or(start, |e| e + 1);
    s[start..end.max(start)].iter().collect()
}

/// One item of Ktor's `parseHeaderValue` (`HttpHeaderValueParser.kt:96-233`).
struct HeaderValue {
    value: String,
    params: Vec<(String, String)>,
}

/// Ktor `parseHeaderValue(text)`: items separated by `,`, each with `;` parameters.
fn parse_header_value(text: &[char]) -> Vec<HeaderValue> {
    let mut items = Vec::new();
    let mut position = 0;
    while position < text.len() {
        position = parse_item(text, position, &mut items);
    }
    items
}

fn parse_item(text: &[char], start: usize, items: &mut Vec<HeaderValue>) -> usize {
    let mut position = start;
    let mut params = Vec::new();
    let mut value_end: Option<usize> = None;
    while position < text.len() {
        match text[position] {
            ',' => {
                items.push(HeaderValue {
                    value: trim(&text[start..value_end.unwrap_or(position)]),
                    params,
                });
                return position + 1;
            }
            ';' => {
                if value_end.is_none() {
                    value_end = Some(position);
                }
                position = parse_parameter(text, position + 1, &mut params);
            }
            _ => position += 1,
        }
    }
    items.push(HeaderValue {
        value: trim(&text[start..value_end.unwrap_or(position)]),
        params,
    });
    position
}

fn parse_parameter(text: &[char], start: usize, params: &mut Vec<(String, String)>) -> usize {
    let add = |params: &mut Vec<(String, String)>, end: usize, value: String| {
        let name = trim(&text[start..end]);
        if !name.is_empty() {
            params.push((name, value));
        }
    };
    let mut position = start;
    while position < text.len() {
        match text[position] {
            '=' => {
                let (end, value) = parse_parameter_value(text, position + 1);
                add(params, position, value);
                return end;
            }
            ';' | ',' => {
                add(params, position, String::new());
                return position;
            }
            _ => position += 1,
        }
    }
    add(params, position, String::new());
    position
}

fn parse_parameter_value(text: &[char], start: usize) -> (usize, String) {
    if text.len() == start {
        return (start, String::new());
    }
    if text[start] == '"' {
        return parse_quoted(text, start + 1);
    }
    let mut position = start;
    while position < text.len() {
        if matches!(text[position], ';' | ',') {
            return (position, trim(&text[start..position]));
        }
        position += 1;
    }
    (position, trim(&text[start..position]))
}

fn parse_quoted(text: &[char], start: usize) -> (usize, String) {
    let mut position = start;
    let mut out = String::new();
    while position < text.len() {
        let c = text[position];
        if c == '"' && next_is_delimiter_or_end(text, position) {
            return (position + 1, out);
        }
        if c == '\\' && position + 1 < text.len() {
            out.push(text[position + 1]);
            position += 2;
            continue;
        }
        out.push(c);
        position += 1;
    }
    // unterminated: the raw text, opening quote included
    (position, text[start - 1..position].iter().collect())
}

fn next_is_delimiter_or_end(text: &[char], start: usize) -> bool {
    let mut position = start + 1;
    while position < text.len() && text[position] == ' ' {
        position += 1;
    }
    position == text.len() || matches!(text[position], ';' | ',')
}

/// Ktor `ContentType.parse(value)` on the header's bytes read as ISO-8859-1: a blank header is
/// `*/*`; the last item of a list is kept (`HeaderValueWithParameters.kt:69-72`,
/// `ContentTypes.kt:135-165`).
pub fn parse_content_type(header: &[u8]) -> Result<ContentType, BodyError> {
    let text: Vec<char> = header.iter().map(|&b| char::from(b)).collect();
    let bad = || BodyError::BadContentType(text.iter().collect());
    let any = || ContentType {
        type_: "*".into(),
        subtype: "*".into(),
        params: Vec::new(),
    };
    if text.iter().all(|&c| kotlin_ws(c)) {
        return Ok(any());
    }
    let Some(item) = parse_header_value(&text).pop() else {
        return Err(bad());
    };
    let parts: Vec<char> = item.value.chars().collect();
    let Some(slash) = parts.iter().position(|&c| c == '/') else {
        if trim(&parts) == "*" {
            return Ok(any());
        }
        return Err(bad());
    };
    let type_ = trim(&parts[..slash]);
    let subtype = trim(&parts[slash + 1..]);
    if type_.is_empty() || type_.contains(' ') || subtype.contains(' ') {
        return Err(bad());
    }
    if subtype.is_empty() || subtype.contains('/') {
        return Err(bad());
    }
    Ok(ContentType {
        type_,
        subtype,
        params: item.params,
    })
}

/// `call.receive<T>()` up to Jackson: the Content-Type check, the charset's parser, an empty body,
/// a `null` root. Returns the root value for a type's decoder.
pub fn receive(content_type: Option<&[u8]>, body: &[u8]) -> Result<Json, BodyError> {
    let content_type = match content_type {
        Some(h) => parse_content_type(h)?,
        None => parse_content_type(b"")?,
    };
    // the charset is chosen before the type check and never fails: unknown is UTF-8
    let source = content_type
        .parameter("charset")
        .and_then(Charset::for_name)
        .map_or(Source::Bytes, Charset::source);
    if !content_type.is_json() {
        return Err(BodyError::CannotTransform);
    }
    match parse_root(body, source)? {
        Json::Null => Err(BodyError::CannotTransform),
        root => Ok(root),
    }
}

/// [`receive`] on a request: the first `Content-Type` value, as Netty's `headers.get` gives it.
pub fn receive_request(headers: &axum::http::HeaderMap, body: &[u8]) -> Result<Json, BodyError> {
    let content_type = headers
        .get(axum::http::header::CONTENT_TYPE)
        .map(axum::http::HeaderValue::as_bytes);
    receive(content_type, body)
}

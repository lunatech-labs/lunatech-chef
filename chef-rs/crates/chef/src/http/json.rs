//! The request JSON tokenizer (U-00d2a): the reading side of Jackson 2.23's parsers for what the
//! legacy accepts, proven by the JVM oracle (`jackson_raw`, `jackson`). Every `JsonReadFeature` is
//! off: no comments, single quotes, unquoted names, leading zeros, `+`, NaN or trailing comma.
//! Parsing stops after the root value, so trailing data is never read (`FAIL_ON_TRAILING_TOKENS`
//! is off). Error texts are masked by `parity.md`; only accept or reject matters.

/// A parsed JSON value. Numbers keep their source text (Jackson's readers coerce from it); objects
/// keep their keys in order, duplicates included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(String),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

/// Input the legacy's parser rejects (a 400 in the routes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonError(pub String);

/// Which of Jackson's parsers reads the body (`JacksonConverter.kt:103-107`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// `readValue(bytes)`: UTF-8, a BOM skipped, UTF-8 checked inside the tokens read.
    Bytes,
    /// `readValue(String(bytes, ISO-8859-1))`: one character per byte, no BOM skip.
    Latin1,
}

/// Nesting depth. Jackson's limit is 1000 (`StreamReadConstraints`), but no request type accepts
/// a document deeper than 2, so any deeper body is a 400 on both sides; 64 keeps the recursive
/// parser far from the stack's end (about 1 KiB per level in debug builds).
const MAX_DEPTH: usize = 64;
/// Jackson's number length limit (`StreamReadConstraints`).
const MAX_NUMBER_LEN: usize = 1000;

/// Parses the root value of a request body.
pub fn parse_root(input: &[u8], source: Source) -> Result<Json, JsonError> {
    // `ByteSourceJsonBootstrapper` looks for a BOM only once it has 4 bytes
    let input = match source {
        Source::Bytes if input.len() >= 4 && input.starts_with(&[0xEF, 0xBB, 0xBF]) => &input[3..],
        _ => input,
    };
    let mut p = Parser {
        s: input,
        i: 0,
        source,
        depth: 0,
    };
    p.skip_ws();
    if p.i >= p.s.len() {
        return Err(JsonError("No content to map due to end-of-input".into()));
    }
    p.value()
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    source: Source,
    depth: usize,
}

impl Parser<'_> {
    fn err<T>(&self, what: &str) -> Result<T, JsonError> {
        Err(JsonError(format!("{what} at byte {}", self.i)))
    }

    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    /// JSON whitespace only: space, tab, LF, CR.
    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.i += 1;
        }
    }

    fn value(&mut self) -> Result<Json, JsonError> {
        match self.peek() {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => self.string().map(Json::String),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(b't') => self.literal(b"true", Json::Bool(true)),
            Some(b'f') => self.literal(b"false", Json::Bool(false)),
            Some(b'n') => self.literal(b"null", Json::Null),
            Some(_) => self.err("Unexpected character"),
            None => self.err("Unexpected end-of-input"),
        }
    }

    fn enter(&mut self) -> Result<(), JsonError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return self.err("Document nesting depth exceeds the maximum allowed");
        }
        Ok(())
    }

    fn object(&mut self) -> Result<Json, JsonError> {
        self.enter()?;
        self.i += 1;
        let mut fields = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.i += 1;
            self.depth -= 1;
            return Ok(Json::Object(fields));
        }
        loop {
            if self.peek() != Some(b'"') {
                return self.err("Expected a double-quote to start a field name");
            }
            let key = self.string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return self.err("Expected a colon to separate field name and value");
            }
            self.i += 1;
            self.skip_ws();
            let value = self.value()?;
            fields.push((key, value));
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.i += 1;
                    self.skip_ws();
                }
                Some(b'}') => {
                    self.i += 1;
                    self.depth -= 1;
                    return Ok(Json::Object(fields));
                }
                Some(_) => return self.err("Expected a comma or a closing brace"),
                None => return self.err("Unexpected end-of-input in an object"),
            }
        }
    }

    fn array(&mut self) -> Result<Json, JsonError> {
        self.enter()?;
        self.i += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.i += 1;
            self.depth -= 1;
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.i += 1;
                    self.skip_ws();
                }
                Some(b']') => {
                    self.i += 1;
                    self.depth -= 1;
                    return Ok(Json::Array(items));
                }
                Some(_) => return self.err("Expected a comma or a closing bracket"),
                None => return self.err("Unexpected end-of-input in an array"),
            }
        }
    }

    fn literal(&mut self, word: &[u8], value: Json) -> Result<Json, JsonError> {
        if self.s[self.i..].starts_with(word) {
            self.i += word.len();
            Ok(value)
        } else {
            self.err("Unrecognized token")
        }
    }

    /// `-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?`, text kept. An integer may have at most
    /// 1000 digits, a float 1000 digits in its integer, fraction and exponent together
    /// (`ParserBase.java:597-616`).
    fn number(&mut self) -> Result<Json, JsonError> {
        let start = self.i;
        if self.peek() == Some(b'-') {
            self.i += 1;
        }
        let int_len = match self.peek() {
            Some(b'0') => {
                self.i += 1;
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return self.err("Invalid numeric value: Leading zeroes not allowed");
                }
                1
            }
            Some(b'1'..=b'9') => self.digits(),
            _ => return self.err("Invalid numeric value"),
        };
        let mut frac_len = 0;
        let mut exp_len = 0;
        if self.peek() == Some(b'.') {
            self.i += 1;
            frac_len = self.digits();
            if frac_len == 0 {
                return self.err("Decimal point not followed by a digit");
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.i += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.i += 1;
            }
            exp_len = self.digits();
            if exp_len == 0 {
                return self.err("Exponent indicator not followed by a digit");
            }
        }
        let len = if frac_len == 0 && exp_len == 0 {
            int_len
        } else {
            int_len + frac_len + exp_len
        };
        if len > MAX_NUMBER_LEN {
            return self.err("Number value length exceeds the maximum allowed");
        }
        // the slice holds only ASCII digits, signs, '.', 'e' and 'E'
        let text = self.s[start..self.i]
            .iter()
            .map(|&b| char::from(b))
            .collect();
        Ok(Json::Number(text))
    }

    fn digits(&mut self) -> usize {
        let start = self.i;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.i += 1;
        }
        self.i - start
    }

    /// A string or a field name. Control characters below 0x20 must be escaped; the escapes are
    /// the standard eight and `\uXXXX`. On the byte path, every raw run is checked as strict UTF-8
    /// (RFC 3629, as `UTF8StreamJsonParser`); on the Latin-1 path each byte is one character.
    fn string(&mut self) -> Result<String, JsonError> {
        self.i += 1;
        let mut out = String::new();
        let mut run = self.i;
        loop {
            let Some(c) = self.peek() else {
                return self.err("Unexpected end-of-input in a string");
            };
            match c {
                b'"' => {
                    self.push_raw(&mut out, run)?;
                    self.i += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.push_raw(&mut out, run)?;
                    self.escape(&mut out)?;
                    run = self.i;
                }
                0x00..=0x1F => return self.err("Illegal unquoted character in a string"),
                _ => self.i += 1,
            }
        }
    }

    /// Appends the raw bytes `run..self.i` of a string.
    fn push_raw(&self, out: &mut String, run: usize) -> Result<(), JsonError> {
        let raw = &self.s[run..self.i];
        match self.source {
            Source::Bytes => match std::str::from_utf8(raw) {
                Ok(text) => out.push_str(text),
                Err(_) => return self.err("Invalid UTF-8"),
            },
            Source::Latin1 => out.extend(raw.iter().map(|&b| char::from(b))),
        }
        Ok(())
    }

    fn escape(&mut self, out: &mut String) -> Result<(), JsonError> {
        self.i += 1;
        let c = match self.peek() {
            Some(b'"') => '"',
            Some(b'\\') => '\\',
            Some(b'/') => '/',
            Some(b'b') => '\u{8}',
            Some(b'f') => '\u{c}',
            Some(b'n') => '\n',
            Some(b'r') => '\r',
            Some(b't') => '\t',
            Some(b'u') => {
                self.i += 1;
                let unit = self.hex4()?;
                out.push(self.utf16_unit(unit)?);
                return Ok(());
            }
            _ => return self.err("Unrecognized character escape"),
        };
        self.i += 1;
        out.push(c);
        Ok(())
    }

    fn hex4(&mut self) -> Result<u16, JsonError> {
        let Some(digits) = self.s.get(self.i..self.i + 4) else {
            return self.err("Unexpected end-of-input in a unicode escape");
        };
        let mut unit = 0u16;
        for &d in digits {
            let Some(v) = char::from(d).to_digit(16) else {
                return self.err("Expected a hex-digit for a character escape sequence");
            };
            unit = unit * 16 + v as u16;
        }
        self.i += 4;
        Ok(unit)
    }

    /// A `\uXXXX` unit; a high surrogate takes the following `\uXXXX` low surrogate. A lone
    /// surrogate is outside the signed input boundary (`parity.md`) and becomes U+FFFD.
    fn utf16_unit(&mut self, unit: u16) -> Result<char, JsonError> {
        if (0xD800..=0xDBFF).contains(&unit) && self.s[self.i..].starts_with(b"\\u") {
            let save = self.i;
            self.i += 2;
            let low = self.hex4()?;
            if (0xDC00..=0xDFFF).contains(&low) {
                let c = 0x10000 + ((u32::from(unit) - 0xD800) << 10) + (u32::from(low) - 0xDC00);
                return Ok(char::from_u32(c).unwrap_or('\u{FFFD}'));
            }
            self.i = save;
        }
        Ok(char::from_u32(u32::from(unit)).unwrap_or('\u{FFFD}'))
    }
}

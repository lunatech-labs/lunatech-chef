//! The golden scenario: 202 steps in capture order, with their requests and expected responses
//! in every form the capture recorded (`capture.py`: `Recorder.case`, `cors_case`, `raw_case`,
//! `observe`, `parse_body`). The golden files are only read.

use std::collections::BTreeMap;
use std::path::Path;

use chrono::NaiveDate;
use serde_json::Value;

/// A golden file or manifest that cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadError(pub String);

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn fail<T>(what: impl Into<String>) -> Result<T, LoadError> {
    Err(LoadError(what.into()))
}

/// The request body, in the form the capture recorded it. `None` and `Bytes(vec![])` are
/// different: no body at all, and an empty body (step 137).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    None,
    /// `body`: a JSON value the capture serialised.
    Json(Value),
    /// `rawBody`: text (the Slack form body; recorded **unquoted**, see the manifest).
    Text(String),
    /// `rawBodyLatin1`: bytes, as ISO-8859-1 characters.
    Bytes(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    /// `anonymous`, `admin`, `normal` or `unverified`.
    pub actor: String,
    pub method: String,
    pub path: String,
    pub body: Body,
    /// Recorded request headers; Slack headers hold `<computed>`.
    pub headers: BTreeMap<String, String>,
    /// How the path was really sent, when it differs from the recorded one (step 159).
    pub path_encoding: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expected {
    pub status: Option<u16>,
    pub content_type: Option<String>,
    /// `null` for an empty body; JSON when the content type says so, else text; a workbook is
    /// `{base64_xlsx, workbook}`.
    pub body: Value,
    /// Recorded response headers (lower-case names); `None` means the header was absent.
    pub headers: Option<BTreeMap<String, Option<String>>>,
    /// The `Access-Control-*`, `Vary` and `Allow` headers of a CORS step, as a whole set.
    pub cors_headers: Option<BTreeMap<String, String>>,
}

impl Expected {
    /// A workbook body (`parse_body` is not used for it: `dump_xlsx` is).
    pub fn is_workbook(&self) -> bool {
        self.body.get("base64_xlsx").is_some()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub n: u32,
    pub interface: String,
    pub file: String,
    pub captured_on: NaiveDate,
    /// `None` for an observe step (105: a mail the monthly job sends, no HTTP call).
    pub request: Option<Request>,
    pub expected: Expected,
    /// The files as written, for what the typed views do not hold (the observe step's mail).
    pub input_raw: Value,
    pub expected_raw: Value,
}

#[derive(Debug, Clone)]
pub struct Scenario {
    pub steps: Vec<Step>,
}

fn read_json(path: &Path) -> Result<Value, LoadError> {
    let text =
        std::fs::read_to_string(path).map_err(|e| LoadError(format!("{}: {e}", path.display())))?;
    serde_json::from_str(&text).map_err(|e| LoadError(format!("{}: {e}", path.display())))
}

fn string_map(v: &Value, what: &str) -> Result<BTreeMap<String, String>, LoadError> {
    let Some(map) = v.as_object() else {
        return fail(format!("{what}: not an object"));
    };
    map.iter()
        .map(|(k, x)| match x.as_str() {
            Some(s) => Ok((k.clone(), s.to_owned())),
            None => fail(format!("{what}: {k} is not a string")),
        })
        .collect()
}

/// `rawBodyLatin1`: every character is one byte.
fn latin1_bytes(s: &str) -> Result<Vec<u8>, LoadError> {
    s.chars()
        .map(|c| u8::try_from(u32::from(c)).or_else(|_| fail(format!("not Latin-1: {c:?}"))))
        .collect()
}

fn parse_request(input: &Value, n: u32) -> Result<Option<Request>, LoadError> {
    let (Some(method), Some(path)) = (
        input.get("method").and_then(Value::as_str),
        input.get("path").and_then(Value::as_str),
    ) else {
        // an observe step has neither; one without the other is a broken file
        return if input.get("method").is_none() && input.get("path").is_none() {
            Ok(None)
        } else {
            fail(format!(
                "step {n}: a method without a path, or a path without a method"
            ))
        };
    };
    let body = match (
        input.get("body"),
        input.get("rawBody"),
        input.get("rawBodyLatin1"),
    ) {
        (_, _, Some(Value::String(s))) => Body::Bytes(latin1_bytes(s)?),
        (_, Some(Value::String(s)), _) => Body::Text(s.clone()),
        (Some(v), _, _) if !v.is_null() => Body::Json(v.clone()),
        _ => Body::None,
    };
    Ok(Some(Request {
        actor: input
            .get("actor")
            .and_then(Value::as_str)
            .unwrap_or("anonymous")
            .to_owned(),
        method: method.to_owned(),
        path: path.to_owned(),
        body,
        headers: match input.get("headers") {
            Some(h) if !h.is_null() => string_map(h, &format!("step {n} headers"))?,
            _ => BTreeMap::new(),
        },
        path_encoding: input
            .get("pathEncoding")
            .and_then(Value::as_str)
            .map(str::to_owned),
    }))
}

fn parse_expected(expected: &Value, n: u32) -> Result<Expected, LoadError> {
    let headers = match expected.get("headers") {
        None | Some(Value::Null) => None,
        Some(Value::Object(map)) => Some(
            map.iter()
                .map(|(k, v)| (k.clone(), v.as_str().map(str::to_owned)))
                .collect(),
        ),
        Some(_) => return fail(format!("step {n}: headers is not an object")),
    };
    let cors_headers = match expected.get("corsHeaders") {
        None | Some(Value::Null) => None,
        Some(v) => Some(string_map(v, &format!("step {n} corsHeaders"))?),
    };
    Ok(Expected {
        status: match expected.get("status") {
            None => None, // an observe step
            Some(v) => match v.as_u64().and_then(|s| u16::try_from(s).ok()) {
                Some(s) => Some(s),
                None => return fail(format!("step {n}: bad status {v}")),
            },
        },
        content_type: expected
            .get("contentType")
            .and_then(Value::as_str)
            .map(str::to_owned),
        body: expected.get("body").cloned().unwrap_or(Value::Null),
        headers,
        cors_headers,
    })
}

fn day(v: &Value, what: &str) -> Result<NaiveDate, LoadError> {
    v.as_str()
        .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
        .map_or_else(|| fail(format!("{what}: no captured_on date")), Ok)
}

impl Scenario {
    /// Loads steps 1-129 from `capture/last-capture.json` and 130-202 from `DECODE/manifest.json`.
    pub fn load(golden: &Path) -> Result<Scenario, LoadError> {
        let mut steps: Vec<Step> = Vec::new();
        for manifest in ["capture/last-capture.json", "DECODE/manifest.json"] {
            let m = read_json(&golden.join(manifest))?;
            let captured_on = day(&m["captured_on"], manifest)?;
            let Some(list) = m["steps"].as_array() else {
                return fail(format!("{manifest}: no steps"));
            };
            for entry in list {
                let (Some(n), Some(interface), Some(file)) = (
                    entry["step"].as_u64().and_then(|n| u32::try_from(n).ok()),
                    entry["interface"].as_str(),
                    entry["file"].as_str(),
                ) else {
                    return fail(format!("{manifest}: bad step entry {entry}"));
                };
                let input_raw = read_json(
                    &golden
                        .join(interface)
                        .join("inputs")
                        .join(format!("{file}.json")),
                )?;
                let expected_raw = read_json(
                    &golden
                        .join(interface)
                        .join("expected")
                        .join(format!("{file}.json")),
                )?;
                if let Some(last) = steps.last()
                    && n != last.n + 1
                {
                    return fail(format!("{manifest}: step {n} follows step {}", last.n));
                }
                steps.push(Step {
                    n,
                    interface: interface.to_owned(),
                    file: file.to_owned(),
                    captured_on,
                    request: parse_request(&input_raw, n)?,
                    expected: parse_expected(&expected_raw, n)?,
                    input_raw,
                    expected_raw,
                });
            }
        }
        Ok(Scenario { steps })
    }

    pub fn step(&self, n: u32) -> Option<&Step> {
        self.steps.iter().find(|s| s.n == n)
    }
}

/// `parse_body` (`capture.py:125-136`), for a live response: an empty body is `null`; JSON when
/// the content type contains `json` (case-sensitive) and the body parses, else the text; a body
/// that is not UTF-8 is `{"binary_bytes": n}`. A workbook is not handled here (`dump_xlsx`,
/// U-00b2).
pub fn parse_body(content_type: &str, raw: &[u8]) -> Value {
    if raw.is_empty() {
        return Value::Null;
    }
    if content_type.contains("json")
        && let Ok(v) = serde_json::from_slice::<Value>(raw)
    {
        return v;
    }
    match std::str::from_utf8(raw) {
        Ok(text) => Value::String(text.to_owned()),
        Err(_) => serde_json::json!({ "binary_bytes": raw.len() }),
    }
}

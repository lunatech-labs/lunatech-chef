//! U-00d2a: the receive gate and the JSON tokenizer against the JVM oracle (the legacy JDK 25,
//! Ktor 3.6.2 and Jackson 2.23.0) and `golden/DECODE` 130-146, 166-168.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use axum::Router;
use axum::body::Bytes;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::put;
use chef::AppState;
use chef::http::body::{Charset, parse_content_type, receive, receive_request};
use chef::http::decode::{LegacyParams, to_uuid_or_null};
use chef::http::json::{Json, Source, parse_root};
use chef::http::requests::{new_office, updated_office};
use common::*;
use serde_json::{Value, json};

fn oracle(kind: &str) -> Vec<Value> {
    let p = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/jvm/jvm-oracle.json"
    );
    let all: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    all.into_iter().filter(|c| c["kind"] == kind).collect()
}

fn expected(c: &Value) -> Option<Value> {
    c["ok"].as_bool().unwrap().then(|| c["value"].clone())
}

fn report(kind: &str, total: usize, wrong: &[String]) {
    assert!(
        wrong.is_empty(),
        "{kind}: {} of {total} differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// The charsets the new system knows by name (`parity.md`: other charsets are outside the
/// signed boundary and fall back to UTF-8, as an unknown name does in the legacy).
fn in_boundary(name: &str) -> bool {
    Charset::for_name(name).is_some()
}

#[test]
fn oracle_ktor_content_type() {
    let cases = oracle("ktor_content_type");
    let (mut wrong, mut outside) = (Vec::new(), 0);
    for c in &cases {
        let input = c["input"].as_str().unwrap();
        // the oracle's input is the header as Ktor saw it: ISO-8859-1 characters, one per byte
        let bytes: Vec<u8> = input
            .chars()
            .map(|ch| u8::try_from(u32::from(ch)).unwrap())
            .collect();
        let got = parse_content_type(&bytes).ok().map(|ct| {
            let charset = ct.parameter("charset").and_then(Charset::for_name);
            let path = match charset.map_or(Source::Bytes, Charset::source) {
                Source::Bytes => "bytes".to_string(),
                Source::Latin1 => "reader:ISO-8859-1".to_string(),
            };
            json!({"type": ct.type_, "subtype": ct.subtype, "json": ct.is_json(),
                   "charset": charset.map(Charset::name), "path": path})
        });
        let mut want = expected(c);
        // a JDK charset outside the boundary (windows-1252): the new system reads UTF-8
        if let Some(w) = want.as_mut()
            && let Some(name) = w["charset"].as_str()
            && !in_boundary(name)
        {
            outside += 1;
            w["charset"] = Value::Null;
            w["path"] = json!("bytes");
        }
        if got != want {
            wrong.push(format!("{input:?}: got {got:?}, legacy {want:?}"));
        }
    }
    report("ktor_content_type", cases.len(), &wrong);
    assert_eq!(cases.len(), 52);
    assert_eq!(outside, 1, "only windows-1252 is outside the boundary");
}

#[test]
fn oracle_charset_for_name() {
    let cases = oracle("charset_for_name");
    let (mut wrong, mut outside) = (Vec::new(), 0);
    for c in &cases {
        let input = c["input"].as_str().unwrap();
        let got = Charset::for_name(input)
            .map(|cs| json!({"name": cs.name(), "bytesPath": cs.source() == Source::Bytes}));
        let mut want = expected(c);
        if want
            .as_ref()
            .is_some_and(|w| !in_boundary(w["name"].as_str().unwrap()))
        {
            outside += 1;
            want = None;
        }
        if got != want {
            wrong.push(format!("{input:?}: got {got:?}, legacy {want:?}"));
        }
    }
    report("charset_for_name", cases.len(), &wrong);
    assert_eq!(cases.len(), 38);
    assert_eq!(outside, 1, "only windows-1252 is outside the boundary");
}

/// `receive` itself over every recorded Content-Type: a body with a UTF-8 `é` decodes as `é` on
/// the byte path, as `Ã©` on the Latin-1 path, and is refused when the legacy refused the header or
/// the type.
#[test]
fn receive_follows_the_recorded_content_types() {
    let body = "{\"city\":\"é\",\"country\":\"N\"}".as_bytes();
    let mut checked = 0;
    for c in oracle("ktor_content_type") {
        let input = c["input"].as_str().unwrap();
        let bytes: Vec<u8> = input
            .chars()
            .map(|ch| u8::try_from(u32::from(ch)).unwrap())
            .collect();
        let got = receive(Some(&bytes), body)
            .and_then(|root| updated_office(&root))
            .ok()
            .map(|o| o.city);
        let want = expected(&c).and_then(|v| {
            if !v["json"].as_bool().unwrap() {
                return None;
            }
            match v["path"].as_str().unwrap() {
                "bytes" => Some("é".to_string()),
                "reader:ISO-8859-1" => Some("Ã©".to_string()),
                _ => Some("é".to_string()), // outside the boundary: read as UTF-8
            }
        });
        assert_eq!(got, want, "{input:?}");
        checked += 1;
    }
    assert_eq!(checked, 52);
    assert!(
        receive(None, body).is_err(),
        "no Content-Type is */*, not JSON"
    );
}

/// The value the oracle records for an office, or `null` for a JSON `null` root.
fn decode_office(class: &str, root: &Json) -> Option<Value> {
    if *root == Json::Null {
        return Some(Value::Null);
    }
    if class.ends_with(".NewOffice") {
        new_office(root)
            .ok()
            .map(|o| json!({"city": o.city, "country": o.country}))
    } else {
        updated_office(root)
            .ok()
            .map(|o| json!({"city": o.city, "country": o.country}))
    }
}

#[test]
fn oracle_jackson_raw_offices() {
    let cases = oracle("jackson_raw");
    let (mut wrong, mut late_null) = (Vec::new(), 0);
    for c in &cases {
        let class = c["class"].as_str().unwrap();
        let path = c["path"].as_str().unwrap();
        let bytes: Vec<u8> = (0..c["inputHex"].as_str().unwrap().len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&c["inputHex"].as_str().unwrap()[i..i + 2], 16).unwrap())
            .collect();
        let source = if path == "bytes" {
            Source::Bytes
        } else {
            Source::Latin1
        };
        let got = parse_root(&bytes, source)
            .ok()
            .and_then(|root| decode_office(class, &root));
        let mut want = expected(c);
        // a late `null` after every field was seen: the legacy keeps a null in a non-null field;
        // outside the signed boundary (`parity.md`), a 400 here
        if want.as_ref().is_some_and(|w| {
            w.as_object()
                .is_some_and(|o| o.values().any(Value::is_null))
        }) {
            late_null += 1;
            want = None;
        }
        if got != want {
            let shown = String::from_utf8_lossy(&bytes);
            wrong.push(format!("{path} {shown:?}: got {got:?}, legacy {want:?}"));
        }
    }
    report("jackson_raw", cases.len(), &wrong);
    assert_eq!(cases.len(), 173);
    assert_eq!(
        late_null, 1,
        "only the late-null duplicate is outside the boundary"
    );
}

/// The existing `jackson` cases of the two office types (the other 13 types are U-00d2b's).
#[test]
fn oracle_jackson_offices() {
    let cases: Vec<Value> = oracle("jackson")
        .into_iter()
        .filter(|c| {
            let class = c["class"].as_str().unwrap();
            class.ends_with(".NewOffice") || class.ends_with(".UpdatedOffice")
        })
        .collect();
    let mut wrong = Vec::new();
    for c in &cases {
        let input = c["input"].as_str().unwrap();
        let got = parse_root(input.as_bytes(), Source::Bytes)
            .ok()
            .and_then(|root| decode_office(c["class"].as_str().unwrap(), &root));
        let want = expected(c);
        if got != want {
            wrong.push(format!("{input:?}: got {got:?}, legacy {want:?}"));
        }
    }
    report("jackson (offices)", cases.len(), &wrong);
    assert_eq!(cases.len(), 50);
}

// ---- golden/DECODE through a test-only PUT /offices/{uuid}, as `Offices.kt:62-70` reads it

/// `Offices.kt:63-64`: the path UUID first (400 `Invalid UUID`), then `receive<UpdatedOffice>()`
/// (any failure a 400). Echoes the decoded city; the real route and its effects are U-01's.
async fn put_office(
    LegacyParams(params): LegacyParams,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if to_uuid_or_null(params.get("uuid")).is_none() {
        return (StatusCode::BAD_REQUEST, "Invalid UUID").into_response();
    }
    match receive_request(&headers, &body).and_then(|root| updated_office(&root)) {
        Ok(office) => office.city.into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.message()).into_response(),
    }
}

fn routes() -> Router<AppState> {
    Router::new().route("/offices/{uuid}", put(put_office))
}

async fn serve() -> String {
    let root = spa_root("body");
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let app = chef::app_with_routes(state(&root), routes());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    addr.to_string()
}

/// Sends the golden request byte for byte: its headers, and the body as ISO-8859-1 bytes.
async fn send(addr: &str, inp: &Value) -> (u16, Vec<u8>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let path = inp["path"].as_str().unwrap().replace(
        "{{office:Rotterdam}}",
        "11111111-2222-4333-8444-555555555555",
    );
    let mut req: Vec<u8> = format!(
        "{} {path} HTTP/1.1\r\nHost: {addr}\r\n",
        inp["method"].as_str().unwrap()
    )
    .into_bytes();
    let body: Vec<u8> = inp["rawBodyLatin1"]
        .as_str()
        .map(|b| {
            b.chars()
                .map(|c| u8::try_from(u32::from(c)).unwrap())
                .collect()
        })
        .unwrap_or_default();
    let mut has_length = false;
    for (k, v) in inp["headers"].as_object().unwrap() {
        has_length |= k.eq_ignore_ascii_case("content-length");
        req.extend(format!("{k}: ").bytes());
        req.extend(
            v.as_str()
                .unwrap()
                .chars()
                .map(|c| u8::try_from(u32::from(c)).unwrap()),
        );
        req.extend(b"\r\n");
    }
    if !has_length {
        req.extend(format!("Content-Length: {}\r\n", body.len()).bytes());
    }
    req.extend(b"Connection: close\r\n\r\n");
    req.extend(&body);
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    stream.write_all(&req).await.unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).await.unwrap();
    let text = String::from_utf8_lossy(&buf);
    let status = text.split_whitespace().nth(1).unwrap().parse().unwrap();
    let at = buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    (status, buf[at..].to_vec())
}

fn step(n: &str) -> (Value, Value) {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.modernisation/golden/DECODE/inputs"
    );
    let name = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .find(|f| f.starts_with(n))
        .unwrap();
    (
        golden(&format!("DECODE/inputs/{name}")),
        golden(&format!("DECODE/expected/{name}")),
    )
}

#[tokio::test]
async fn golden_receive_gate_130_to_146_and_166_to_168() {
    let addr = serve().await;
    let mut steps: Vec<String> = (130..=146).map(|n| n.to_string()).collect();
    steps.extend(["166", "167", "168"].map(String::from));
    for n in steps {
        let (inp, exp) = step(&n);
        if inp["method"] == "GET" {
            continue; // 143 and 145 are read-backs, compared below
        }
        let (status, _) = send(&addr, &inp).await;
        assert_eq!(json!(status), exp["status"], "step {n}");
    }
}

/// 142 and 144 send `charset=ISO-8859-1`; the read-backs 143 and 145 show the city the legacy
/// decoded: `Rötterdam` from the byte `F6`, and `RÃ¶tterdam` from the bytes `C3 B6`.
#[tokio::test]
async fn golden_latin1_city_142_to_145() {
    let addr = serve().await;
    for (put, get) in [("142", "143"), ("144", "145")] {
        let (inp, _) = step(put);
        let (_, read_back) = step(get);
        let (status, body) = send(&addr, &inp).await;
        assert_eq!(status, 200, "step {put}");
        assert_eq!(
            json!(String::from_utf8(body).unwrap()),
            read_back["body"]["city"],
            "step {put}: the city as stored"
        );
    }
}

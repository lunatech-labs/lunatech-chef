//! U-00d1: scalar decoders and parameters against the JVM oracle (the legacy JDK 25 and classpath)
//! and `golden/DECODE`.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use axum::Router;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use chef::AppState;
use chef::http::auth::Principal;
use chef::http::decode::{
    LegacyParams, Params, decode_query, kotlin_to_int, ktor_decode_url_part, local_date_parse,
    to_uuid_or_null, uuid_from_string,
};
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

fn check(kind: &str, decode: impl Fn(&str) -> Option<Value>) -> usize {
    let cases = oracle(kind);
    let mut wrong = Vec::new();
    for c in &cases {
        let input = c["input"].as_str().unwrap();
        let got = decode(input);
        let expected = if c["ok"].as_bool().unwrap() {
            Some(c["value"].clone())
        } else {
            None
        };
        if got != expected {
            wrong.push(format!("{input:?}: got {got:?}, legacy {expected:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{kind}: {} of {} differ:\n{}",
        wrong.len(),
        cases.len(),
        wrong.join("\n")
    );
    cases.len()
}

#[test]
fn oracle_uuid_from_string() {
    let n = check("uuid_fromString", |s| {
        uuid_from_string(s).ok().map(|u| json!(u.to_string()))
    });
    assert_eq!(n, 48);
}

#[test]
fn oracle_local_date_parse() {
    let n = check("localdate_parse", |s| {
        local_date_parse(s).ok().map(|d| json!(d.to_string()))
    });
    assert_eq!(n, 42);
}

#[test]
fn oracle_kotlin_to_int() {
    let n = check("kotlin_toInt", |s| kotlin_to_int(s).ok().map(|i| json!(i)));
    assert_eq!(n, 22);
}

/// The query of a request target as hyper hands it over (`Uri::query`): after the first `?`,
/// up to a `#`.
fn query_of(target: &str) -> &str {
    let target = target.split('#').next().unwrap_or("");
    target.split_once('?').map_or("", |(_, q)| q)
}

/// The parameter map with its names in insertion order, as `{"value": .., "order": [..]}`.
fn as_oracle(m: Vec<(String, Vec<String>)>) -> Value {
    let order: Vec<&String> = m.iter().map(|(k, _)| k).collect();
    let value: serde_json::Map<String, Value> =
        m.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    json!({"value": value, "order": order})
}

/// The Netty kinds compare the names' insertion order too (`order` in the fixture).
fn check_netty(kind: &str) -> usize {
    let cases = oracle(kind);
    let mut wrong = Vec::new();
    for c in &cases {
        let input = c["input"].as_str().unwrap();
        let got = decode_query(query_of(input)).ok().map(as_oracle);
        let expected = if c["ok"].as_bool().unwrap() {
            Some(json!({"value": c["value"], "order": c["order"]}))
        } else {
            None
        };
        if got != expected {
            wrong.push(format!("{input:?}: got {got:?}, legacy {expected:?}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "{kind}: {} of {} differ:\n{}",
        wrong.len(),
        cases.len(),
        wrong.join("\n")
    );
    cases.len()
}

#[test]
fn oracle_netty_query() {
    assert_eq!(check_netty("netty_query"), 36);
}

/// Raw non-ASCII bytes in the target: Netty reads them as ISO-8859-1 (`é` is `Ã©`).
#[test]
fn oracle_netty_raw_target() {
    assert_eq!(check_netty("netty_raw_target"), 9);
}

/// Ktor `decodeURLPart`. The fixture's inputs are what Netty saw (ISO-8859-1 characters); the
/// new system gets the same bytes from hyper as UTF-8 text.
#[test]
fn oracle_ktor_decode_url_part() {
    let n = check("ktor_decode_url_part", |s| {
        let bytes: Vec<u8> = s
            .chars()
            .map(|c| u8::try_from(u32::from(c)).unwrap())
            .collect();
        let raw = String::from_utf8(bytes).unwrap();
        ktor_decode_url_part(&raw).ok().map(|v| json!(v))
    });
    assert_eq!(n, 19);
}

#[test]
fn to_uuid_or_null_mirrors_route_utils() {
    assert!(to_uuid_or_null(None).is_none());
    assert!(to_uuid_or_null(Some("nope")).is_none());
    assert!(to_uuid_or_null(Some("1-1-1-1-1")).is_some());
}

#[test]
fn params_merge_query_first_and_case_insensitive() {
    let q = decode_query("A=1&a=2&uuid=fromquery").unwrap();
    let p = Params::new(
        &q,
        &[
            ("uuid".into(), "frompath".into()),
            ("id".into(), "p".into()),
        ],
    );
    assert_eq!(p.get("a"), Some("1"), "first value, names without case");
    assert_eq!(p.get("UUID"), Some("fromquery"), "query overrides path");
    assert_eq!(p.get("id"), Some("p"), "path fills a missing name");
    assert_eq!(p.get("x"), None);
}

// ---- golden/DECODE through test-only routes that decode as the legacy routes do

fn bad_request() -> Response {
    (StatusCode::BAD_REQUEST, "masked").into_response()
}

/// `SchedulesWithMenusInfo.kt:24-28`: `fromdate` by `LocalDate.parse`, `office` by
/// `UUID.fromString`, each only when present.
async fn schedules_filter(LegacyParams(params): LegacyParams) -> Response {
    let date = params.get("fromdate").map(local_date_parse).transpose();
    let office = params.get("office").map(uuid_from_string).transpose();
    match (date, office) {
        (Ok(d), Ok(o)) => format!("{:?}|{:?}", d.map(|d| d.to_string()), o).into_response(),
        _ => bad_request(),
    }
}

/// `Offices.kt:52`: `call.parameters[UUID_PARAM].toUUIDOrNull()`.
async fn office_by_uuid(LegacyParams(params): LegacyParams) -> Response {
    match to_uuid_or_null(params.get("uuid")) {
        Some(u) => u.to_string().into_response(),
        None => (StatusCode::BAD_REQUEST, "Invalid UUID").into_response(),
    }
}

/// `Reports.kt:30-31`: `year` and `month` by `toInt()`. The month check is U-07's.
async fn reports(LegacyParams(params): LegacyParams) -> Response {
    let year = params.get("year").map(kotlin_to_int).transpose();
    let month = params.get("month").map(kotlin_to_int).transpose();
    match (year, month) {
        (Ok(Some(y)), Ok(Some(m))) => format!("{y}|{m}").into_response(),
        _ => bad_request(),
    }
}

/// `Offices.kt`: `GET /offices` reads no parameter; `POST /offices` is guarded (an admin token).
async fn offices_list() -> &'static str {
    "[]"
}

async fn offices_create(_who: Principal) -> StatusCode {
    StatusCode::CREATED
}

/// A route with a path parameter that is not `uuid`, to show the path value is used only by name.
async fn path_only(LegacyParams(params): LegacyParams) -> String {
    format!("{:?}", params.get("id"))
}

fn routes() -> Router<AppState> {
    Router::new()
        .route("/offices", get(offices_list).post(offices_create))
        .route("/things/{id}", get(path_only))
        .route("/schedulesWithMenusInfo", get(schedules_filter))
        .route("/offices/{uuid}", get(office_by_uuid))
        .route("/reports", get(reports))
}

const ROTTERDAM: &str = "11111111-2222-4333-8444-555555555555";
const AMSTERDAM: &str = "aaaaaaaa-bbbb-4ccc-8ddd-eeeeeeeeeeee";

fn bind(path: &str) -> String {
    path.replace("{{office:Rotterdam}}", ROTTERDAM)
        .replace("{{office:Amsterdam}}", AMSTERDAM)
}

async fn serve() -> String {
    let root = spa_root("decode");
    let s = state(&root);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let app = chef::app_with_routes(s, routes());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

/// Raw request (no client-side URL normalisation), as the capture sent it.
async fn raw_get(base: &str, path: &str) -> (u16, String) {
    raw(base, "GET", path).await
}

async fn raw(base: &str, method: &str, path: &str) -> (u16, String) {
    let (status, _, body) = raw_full(base, method, path).await;
    (status, body)
}

/// Status, lower-cased response headers, body.
async fn raw_full(base: &str, method: &str, path: &str) -> (u16, Vec<(String, String)>, String) {
    raw_with(base, method, path, "").await
}

/// `extra` is header lines, each ending in CRLF.
async fn raw_with(
    base: &str,
    method: &str,
    path: &str,
    extra: &str,
) -> (u16, Vec<(String, String)>, String) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let addr = base.trim_start_matches("http://");
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let req = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nContent-Length: 0\r\n{extra}Connection: close\r\n\r\n"
    );
    stream.write_all(req.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).await.unwrap();
    let text = String::from_utf8_lossy(&buf).to_string();
    let status = text.split_whitespace().nth(1).unwrap().parse().unwrap();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
    let headers = head
        .lines()
        .skip(1)
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_owned()))
        .collect();
    (status, headers, body.to_string())
}

fn step(n: &str) -> (Value, Value) {
    let inp = std::fs::read_dir(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.modernisation/golden/DECODE/inputs"
    ))
    .unwrap()
    .map(|e| e.unwrap().file_name().into_string().unwrap())
    .find(|f| f.starts_with(n))
    .unwrap();
    (
        golden(&format!("DECODE/inputs/{inp}")),
        golden(&format!("DECODE/expected/{inp}")),
    )
}

#[tokio::test]
async fn golden_query_steps_147_to_156_statuses() {
    let base = serve().await;
    for n in [
        "147", "148", "149", "150", "151", "152", "153", "154", "155", "156",
    ] {
        let (inp, exp) = step(n);
        // D±n dates are relative to the capture day; any concrete date decodes the same way.
        let path = bind(inp["path"].as_str().unwrap()).replace("D+0", "2026-12-15");
        let (status, _) = raw_get(&base, &path).await;
        assert_eq!(json!(status), exp["status"], "step {n}: {path}");
    }
}

#[tokio::test]
async fn golden_case_insensitive_names_decode_the_same_value() {
    let base = serve().await;
    let (_, a) = raw_get(&base, "/schedulesWithMenusInfo?fromdate=2026-12-15").await;
    let (_, b) = raw_get(&base, "/schedulesWithMenusInfo?FROMDATE=2026-12-15").await;
    assert_eq!(a, b);
    assert!(
        a.contains("2026-12-15"),
        "the filter is read, not ignored (golden 148 = 147)"
    );
}

#[tokio::test]
async fn golden_path_versus_query_157_to_159() {
    let base = serve().await;
    let (inp, exp) = step("157");
    let (status, body) = raw_get(&base, &bind(inp["path"].as_str().unwrap())).await;
    assert_eq!(json!(status), exp["status"]);
    assert_eq!(
        body, AMSTERDAM,
        "157: the query uuid overrides the path (legacy answers Amsterdam)"
    );
    let (inp, exp) = step("158");
    let (status, body) = raw_get(&base, &bind(inp["path"].as_str().unwrap())).await;
    assert_eq!(json!(status), exp["status"]);
    assert_eq!(body, ROTTERDAM, "158: invalid path, valid query");
    let (_, exp) = step("159");
    let (status, body) = raw_get(
        &base,
        &format!("/offices/{}", ROTTERDAM.replace('-', "%2D")),
    )
    .await;
    assert_eq!(json!(status), exp["status"]);
    assert_eq!(body, ROTTERDAM, "159: percent-encoded dashes in the path");
}

#[tokio::test]
async fn golden_to_int_160_to_164() {
    let base = serve().await;
    for (n, decoded) in [
        ("160", Some("2023|1")),
        ("161", None),
        ("162", None),
        ("163", Some("2023|13")),
        ("164", Some("2023|1")),
    ] {
        let (inp, exp) = step(n);
        let (status, body) = raw_get(&base, inp["path"].as_str().unwrap()).await;
        match decoded {
            Some(v) => {
                assert_eq!(body, v, "step {n}");
                if n != "163" {
                    assert_eq!(json!(status), exp["status"], "step {n}");
                } // 163: toInt succeeds; the 400 comes from withMonth(13), U-07
            }
            None => assert_eq!(json!(status), exp["status"], "step {n}"),
        }
    }
}

#[tokio::test]
async fn golden_bad_percent_is_400_on_routed_calls_165_169_171() {
    let base = serve().await;
    for n in ["165", "169", "170", "171"] {
        let (inp, exp) = step(n);
        let (status, body) = raw_get(&base, inp["path"].as_str().unwrap()).await;
        assert_eq!(json!(status), exp["status"], "step {n}");
        assert_eq!(json!(body), exp["body"], "step {n}: same text");
    }
}

#[tokio::test]
async fn golden_bad_percent_only_on_routed_calls_172_to_176() {
    let base = serve().await;
    for n in ["172", "173", "174", "175", "176"] {
        let (inp, exp) = step(n);
        let method = inp["method"].as_str().unwrap();
        let (status, body) = raw(&base, method, inp["path"].as_str().unwrap()).await;
        assert_eq!(json!(status), exp["status"], "step {n}: {method}");
        let expected_body = exp["body"].as_str().unwrap_or("");
        assert_eq!(body, expected_body, "step {n}: body");
    }
}

#[tokio::test]
async fn bad_percent_beats_authentication_and_good_query_reaches_it() {
    let base = serve().await;
    // 176 is the golden step; a good query on the same guarded route still gets the 401
    let (status, _) = raw(&base, "POST", "/offices?a=1").await;
    assert_eq!(
        status, 401,
        "authentication still runs when the query decodes"
    );
}

#[tokio::test]
async fn golden_unicode_names_177_178_are_an_accepted_difference() {
    // parity.md, input boundary (signed 2026-12-15): names match ignoring ASCII case only. The
    // legacy finds `uuıd` / `uuİd` as `uuid` (Amsterdam); the new system keeps the path value.
    let base = serve().await;
    for n in ["177", "178"] {
        let (inp, exp) = step(n);
        assert_eq!(exp["status"], json!(200), "step {n}: the legacy answered");
        let (status, body) = raw_get(&base, &bind(inp["path"].as_str().unwrap())).await;
        assert_eq!(status, 200, "step {n}");
        assert_eq!(
            body, ROTTERDAM,
            "step {n}: classified difference, path value kept"
        );
    }
}

#[tokio::test]
async fn path_parameters_reach_legacy_params_by_name() {
    let base = serve().await;
    let (status, body) = raw_get(&base, "/things/a%2Db?ID=q").await;
    assert_eq!(status, 200);
    assert_eq!(body, "Some(\"q\")", "query first, names without case");
    let (_, body) = raw_get(&base, "/things/a%2Db").await;
    assert_eq!(body, "Some(\"a-b\")", "percent-decoded path value");
}

/// A bad `%` in the path (179-183), HEAD (184-191), and no `Allow` header (174, 179-192).
#[tokio::test]
async fn golden_routing_edge_179_to_192() {
    let base = serve().await;
    let steps = [
        "174", "179", "180", "181", "182", "183", "184", "185", "186", "187", "188", "189", "190",
        "191", "192",
    ];
    for n in steps {
        let (inp, exp) = step(n);
        let method = inp["method"].as_str().unwrap();
        let path = inp["path"].as_str().unwrap();
        let (status, headers, body) = raw_full(&base, method, path).await;
        assert_eq!(json!(status), exp["status"], "step {n}: {method} {path}");
        assert_eq!(body, exp["body"].as_str().unwrap_or(""), "step {n}: body");
        assert!(
            !headers.iter().any(|(k, _)| k == "allow"),
            "step {n}: the legacy sends no Allow header"
        );
    }
}

#[test]
fn ktor_path_segments_are_split_before_decoding() {
    // `%2F` inside a segment is no separator (Ktor `SegmentedPath`); `+` stays a `+`
    assert_eq!(ktor_decode_url_part("a%2Fb").unwrap(), "a/b");
    assert_eq!(ktor_decode_url_part("a+b").unwrap(), "a+b");
}

#[tokio::test]
async fn path_parameters_are_ktor_decoded_segments() {
    let base = serve().await;
    let (_, body) = raw_get(&base, "/things/a%2Fb").await;
    assert_eq!(
        body, "Some(\"a/b\")",
        "an encoded slash stays inside the segment"
    );
    let (_, body) = raw_get(&base, "/things/%FF+x").await;
    assert_eq!(
        body, "Some(\"\u{fffd}+x\")",
        "invalid UTF-8 replaced, plus kept"
    );
}

/// CORS runs before the routing edge: its headers are on the edge's answers (193-195).
#[tokio::test]
async fn golden_routing_edge_keeps_cors_headers_193_to_195() {
    let base = serve().await;
    for n in ["193", "194", "195"] {
        let (inp, exp) = step(n);
        let method = inp["method"].as_str().unwrap();
        let path = inp["path"].as_str().unwrap();
        let origin = inp["headers"]["Origin"].as_str().unwrap();
        let (status, headers, body) =
            raw_with(&base, method, path, &format!("Origin: {origin}\r\n")).await;
        assert_eq!(json!(status), exp["status"], "step {n}");
        assert_eq!(body, exp["body"].as_str().unwrap_or(""), "step {n}: body");
        for (name, value) in exp["headers"].as_object().unwrap() {
            let got = headers
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str());
            assert_eq!(got, value.as_str(), "step {n}: header {name}");
        }
    }
}

/// Empty path segments are skipped by routing; a trailing slash is not (196-202). The 200 bodies
/// belong to the routes' units: here, the status and which route answered (the SPA index or not).
#[tokio::test]
async fn golden_empty_segments_and_trailing_slash_196_to_201() {
    let base = serve().await;
    for n in ["196", "197", "198", "199", "200", "201", "202"] {
        let (inp, exp) = step(n);
        let method = inp["method"].as_str().unwrap();
        let path = bind(inp["path"].as_str().unwrap());
        let (status, headers, body) = raw_with(&base, method, &path, "").await;
        assert_eq!(json!(status), exp["status"], "step {n}: {method} {path}");
        let legacy_spa = exp["contentType"]
            .as_str()
            .unwrap_or("")
            .starts_with("text/html");
        let got_spa = headers
            .iter()
            .any(|(k, v)| k == "content-type" && v.starts_with("text/html"));
        assert_eq!(got_spa, legacy_spa, "step {n}: SPA index or route");
        if n == "198" {
            assert_eq!(
                body, ROTTERDAM,
                "step {n}: the uuid segment after the empty one"
            );
        }
    }
}

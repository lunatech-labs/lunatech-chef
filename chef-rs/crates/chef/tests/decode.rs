//! U-00d1: scalar decoders and parameters against the JVM oracle (the legacy JDK 25 and classpath)
//! and `golden/DECODE`.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use std::collections::BTreeMap;

use axum::Router;
use axum::extract::{Path, RawQuery};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use chef::AppState;
use chef::http::decode::{
    Params, decode_query, kotlin_to_int, local_date_parse, to_uuid_or_null, uuid_from_string,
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
    assert_eq!(n, 35);
}

#[test]
fn oracle_kotlin_to_int() {
    let n = check("kotlin_toInt", |s| kotlin_to_int(s).ok().map(|i| json!(i)));
    assert_eq!(n, 22);
}

#[test]
fn oracle_netty_query() {
    let n = check("netty_query", |uri| {
        // the oracle decodes whole URIs ("/p?..."): the query is what follows the first '?' or '#'
        let start = uri.find(['?', '#']).unwrap_or(uri.len());
        let raw = &uri[start..];
        let raw = raw
            .strip_prefix('?')
            .unwrap_or(if raw.starts_with('#') { "" } else { raw });
        decode_query(raw).ok().map(|m| {
            let map: BTreeMap<String, Value> = m.into_iter().map(|(k, v)| (k, json!(v))).collect();
            json!(map)
        })
    });
    assert_eq!(n, 36);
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
async fn schedules_filter(RawQuery(q): RawQuery) -> Response {
    let params = Params::new(&decode_query(q.as_deref().unwrap_or("")).unwrap(), &[]);
    let date = params.get("fromdate").map(local_date_parse).transpose();
    let office = params.get("office").map(uuid_from_string).transpose();
    match (date, office) {
        (Ok(d), Ok(o)) => format!("{:?}|{:?}", d.map(|d| d.to_string()), o).into_response(),
        _ => bad_request(),
    }
}

/// `Offices.kt:52`: `call.parameters[UUID_PARAM].toUUIDOrNull()`.
async fn office_by_uuid(Path(uuid): Path<String>, RawQuery(q): RawQuery) -> Response {
    let params = Params::new(
        &decode_query(q.as_deref().unwrap_or("")).unwrap(),
        &[("uuid".into(), uuid)],
    );
    match to_uuid_or_null(params.get("uuid")) {
        Some(u) => u.to_string().into_response(),
        None => (StatusCode::BAD_REQUEST, "Invalid UUID").into_response(),
    }
}

/// `Reports.kt:30-31`: `year` and `month` by `toInt()`. The month check is U-07's.
async fn reports(RawQuery(q): RawQuery) -> Response {
    let params = Params::new(&decode_query(q.as_deref().unwrap_or("")).unwrap(), &[]);
    let year = params.get("year").map(kotlin_to_int).transpose();
    let month = params.get("month").map(kotlin_to_int).transpose();
    match (year, month) {
        (Ok(Some(y)), Ok(Some(m))) => format!("{y}|{m}").into_response(),
        _ => bad_request(),
    }
}

fn routes() -> Router<AppState> {
    Router::new()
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
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let addr = base.trim_start_matches("http://");
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let req = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).await.unwrap();
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).await.unwrap();
    let text = String::from_utf8_lossy(&buf).to_string();
    let status = text.split_whitespace().nth(1).unwrap().parse().unwrap();
    let body = text.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
    (status, body)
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
async fn golden_bad_percent_is_400_everywhere_before_auth() {
    let base = serve().await;
    for n in ["165", "169", "170", "171"] {
        let (inp, exp) = step(n);
        let (status, body) = raw_get(&base, inp["path"].as_str().unwrap()).await;
        assert_eq!(json!(status), exp["status"], "step {n}");
        assert_eq!(json!(body), exp["body"], "step {n}: same text");
    }
}

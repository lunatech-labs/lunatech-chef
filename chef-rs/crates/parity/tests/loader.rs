//! U-00b1a: the scenario loader on small made-up golden folders (what it refuses), and
//! `parse_body` on live-response shapes.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use std::path::{Path, PathBuf};

use parity::scenario::{Body, Scenario, parse_body};
use serde_json::{Value, json};

/// A fresh golden folder under the temp dir: two manifests and the files of `steps`
/// (`(n, input, expected)`, all in interface `A-01`).
fn golden(tag: &str, steps: &[(u32, Value, Value)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("parity-loader-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for sub in ["capture", "DECODE", "A-01/inputs", "A-01/expected"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    let entries: Vec<Value> = steps
        .iter()
        .map(|(n, _, _)| json!({"step": n, "interface": "A-01", "file": format!("{n:03}-x")}))
        .collect();
    write(
        &dir.join("capture/last-capture.json"),
        &json!({"captured_on": "2026-12-14", "steps": entries}),
    );
    write(
        &dir.join("DECODE/manifest.json"),
        &json!({"captured_on": "2026-12-15", "steps": []}),
    );
    for (n, input, expected) in steps {
        write(&dir.join(format!("A-01/inputs/{n:03}-x.json")), input);
        write(&dir.join(format!("A-01/expected/{n:03}-x.json")), expected);
    }
    dir
}

fn write(path: &Path, v: &Value) {
    std::fs::write(path, serde_json::to_string(v).unwrap()).unwrap();
}

fn get(path: &str) -> Value {
    json!({"step": 1, "actor": "anonymous", "method": "GET", "path": path, "body": null})
}

fn ok_response() -> Value {
    json!({"status": 200, "contentType": "", "body": null})
}

#[test]
fn a_small_scenario_loads_with_every_body_form() {
    let mut text = get("/a");
    text["rawBody"] = json!("foo=bar");
    let mut empty = get("/b");
    empty["rawBodyLatin1"] = json!("");
    let mut bytes = get("/c");
    bytes["rawBodyLatin1"] = json!("h\u{e9}");
    let mut none = get("/d");
    none["rawBodyLatin1"] = Value::Null;
    let mut js = get("/e");
    js["body"] = json!({"k": 1});
    let observe = json!({"trigger": "job", "step": 6});
    let dir = golden(
        "forms",
        &[
            (1, text, ok_response()),
            (2, empty, ok_response()),
            (3, bytes, ok_response()),
            (4, none, ok_response()),
            (5, js, ok_response()),
            (6, observe, json!({"from": "chef@lunatech.nl"})),
        ],
    );
    let sc = Scenario::load(&dir).unwrap();
    let body = |n: u32| sc.step(n).unwrap().request.as_ref().unwrap().body.clone();
    assert_eq!(body(1), Body::Text("foo=bar".into()));
    assert_eq!(body(2), Body::Bytes(vec![]), "an empty body is not no body");
    assert_eq!(
        body(3),
        Body::Bytes(vec![b'h', 0xe9]),
        "ISO-8859-1: one byte per character"
    );
    assert_eq!(body(4), Body::None);
    assert_eq!(body(5), Body::Json(json!({"k": 1})));
    assert!(
        sc.step(6).unwrap().request.is_none(),
        "an observe step has no request"
    );
    assert_eq!(sc.step(6).unwrap().expected.status, None);
}

#[test]
fn a_broken_golden_is_refused_not_guessed() {
    let err = |tag: &str, steps: &[(u32, Value, Value)]| {
        Scenario::load(&golden(tag, steps)).unwrap_err().0
    };
    // a gap in the step numbers
    let msg = err(
        "gap",
        &[(1, get("/a"), ok_response()), (3, get("/b"), ok_response())],
    );
    assert!(msg.contains("step 3 follows step 1"), "{msg}");
    // a method without a path
    let mut half = get("/a");
    half.as_object_mut().unwrap().remove("path");
    assert!(err("half", &[(1, half, ok_response())]).contains("without"));
    // a status that is not a status
    let bad = json!({"status": "ok", "contentType": "", "body": null});
    assert!(err("status", &[(1, get("/a"), bad)]).contains("bad status"));
    // a character that is not Latin-1 in a Latin-1 body
    let mut wide = get("/a");
    wide["rawBodyLatin1"] = json!("\u{20ac}");
    assert!(err("wide", &[(1, wide, ok_response())]).contains("not Latin-1"));
    // a file that is missing
    let dir = golden("missing", &[(1, get("/a"), ok_response())]);
    std::fs::remove_file(dir.join("A-01/expected/001-x.json")).unwrap();
    assert!(Scenario::load(&dir).is_err());
}

#[test]
fn parse_body_follows_the_capture() {
    // an empty body is null, whatever the content type
    assert_eq!(parse_body("application/json", b""), Value::Null);
    assert_eq!(parse_body("", b""), Value::Null);
    // JSON when the content type contains "json" and the body parses
    assert_eq!(
        parse_body("application/json", br#"{"a": [1]}"#),
        json!({"a": [1]})
    );
    assert_eq!(parse_body("application/vnd.api+json", b"[]"), json!([]));
    // not JSON when the type says otherwise, and "json" is case-sensitive
    assert_eq!(
        parse_body("text/plain; charset=UTF-8", b"[1]"),
        json!("[1]")
    );
    assert_eq!(parse_body("application/JSON", b"[1]"), json!("[1]"));
    // JSON that does not parse falls back to the text
    assert_eq!(parse_body("application/json", b"{oops"), json!("{oops"));
    // not UTF-8 is a byte count
    assert_eq!(
        parse_body("application/octet-stream", &[0xff, 0xfe, 0x00]),
        json!({"binary_bytes": 3})
    );
    assert_eq!(
        parse_body("application/json", &[0xc3]),
        json!({"binary_bytes": 1})
    );
}

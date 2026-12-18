//! U-00b1b: Slack encoding and signing against vectors computed by the capture's own Python, and
//! the request builder on representative steps of both of the capture's styles, byte for byte.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use std::collections::BTreeSet;

use parity::client::{HttpRequest, encode};
use parity::labels::Labels;
use parity::manifest::{Manifest, SlackVariant};
use parity::request::{BuildContext, BuildError, build};
use parity::scenario::{Body, Scenario};
use parity::slack;
use parity::{golden_dir, manifest_path};
use regex::Regex;
use serde_json::Value;

const NOW: i64 = 1_797_249_600; // 2026-12-14 12:00:00 UTC

fn vectors() -> Value {
    let text = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/slack-vectors.json"),
    )
    .unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn quote_is_pythons_quote() {
    // `urllib.parse.quote("a b+c/d é~_.-!*'()")`
    assert_eq!(
        slack::quote("a b+c/d \u{e9}~_.-!*'()"),
        "a%20b%2Bc/d%20%C3%A9~_.-%21%2A%27%28%29"
    );
    assert_eq!(slack::quote(""), "");
    assert_eq!(
        slack::quote("{\"k\": [1, 2]}"),
        "%7B%22k%22%3A%20%5B1%2C%202%5D%7D"
    );
}

#[test]
fn the_wire_body_and_both_signatures_equal_the_captures() {
    let v = vectors();
    let ts: i64 = v["timestamp"].as_str().unwrap().parse().unwrap();
    assert_eq!(ts, NOW);
    let steps = v["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 8);
    for s in steps {
        let n = s["step"].as_u64().unwrap();
        let wire = slack::wire_body(s["resolved"].as_str().unwrap());
        assert_eq!(wire, s["wire"].as_str().unwrap(), "step {n}: the wire body");
        assert_eq!(
            slack::signature(v["secret"].as_str().unwrap(), ts, wire.as_bytes()).unwrap(),
            s["sig_valid"].as_str().unwrap(),
            "step {n}: the signature"
        );
        assert_eq!(
            slack::signature(v["wrong_secret"].as_str().unwrap(), ts, wire.as_bytes()).unwrap(),
            s["sig_wrong"].as_str().unwrap(),
            "step {n}: the wrong-secret signature"
        );
    }
    // step 90 has no payload= part: it goes as it is
    assert_eq!(slack::wire_body("foo=bar"), "foo=bar");
}

#[test]
fn the_three_variants_sign_as_the_capture_did() {
    let m = Manifest::load(&manifest_path()).unwrap();
    let v = vectors();
    let body = v["steps"][0]["wire"].as_str().unwrap().as_bytes();
    let valid = slack::sign(&m.slack, SlackVariant::Valid, body, NOW).unwrap();
    assert_eq!(valid.timestamp, NOW.to_string());
    assert_eq!(
        valid.signature,
        v["steps"][0]["sig_valid"].as_str().unwrap()
    );
    let wrong = slack::sign(&m.slack, SlackVariant::WrongSecret, body, NOW).unwrap();
    assert_eq!(wrong.timestamp, NOW.to_string());
    assert_eq!(
        wrong.signature,
        v["steps"][0]["sig_wrong"].as_str().unwrap()
    );
    let stale = slack::sign(&m.slack, SlackVariant::StaleTimestamp, body, NOW).unwrap();
    assert_eq!(stale.timestamp, (NOW - 600).to_string());
    assert_eq!(
        stale.signature,
        slack::signature(&m.slack.secret, NOW - 600, body).unwrap(),
        "signed with the right secret at the earlier instant"
    );
    assert_ne!(stale.signature, valid.signature);
}

// ---- the request builder

struct World {
    sc: Scenario,
    m: Manifest,
    labels: Labels,
}

fn world() -> World {
    let sc = Scenario::load(&golden_dir()).unwrap();
    let m = Manifest::load(&manifest_path()).unwrap();
    let mut labels = Labels::new(m.pinned_day, 4);
    let re = Regex::new(r"\{\{([^{}]*)\}\}").unwrap();
    let mut all = BTreeSet::new();
    for s in &sc.steps {
        for t in [s.input_raw.to_string(), s.expected_raw.to_string()] {
            all.extend(re.captures_iter(&t).map(|c| c[1].to_owned()));
        }
    }
    for (i, l) in all.iter().enumerate() {
        if l.starts_with("new-") {
            labels.bind_synthetic(l).unwrap();
        } else {
            labels.bind(&format!("00000000-0000-4000-8000-{:012x}", i + 1), l);
        }
    }
    World { sc, m, labels }
}

fn req(w: &World, n: u32, token: Option<&str>) -> Result<HttpRequest, BuildError> {
    let ctx = BuildContext {
        host: "127.0.0.1:1",
        token,
        slack: &w.m.slack,
        now: NOW,
    };
    build(w.sc.step(n).unwrap(), w.m.step(n).unwrap(), &w.labels, &ctx)
}

fn header<'a>(r: &'a HttpRequest, name: &str) -> Option<&'a str> {
    r.headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

#[test]
fn a_plain_get_in_the_urllib_style() {
    let w = world();
    let r = req(&w, 1, None).unwrap();
    assert_eq!(
        (r.method.as_str(), r.target.as_str()),
        ("GET", "/health-check")
    );
    assert_eq!(header(&r, "host"), Some("127.0.0.1:1"));
    assert_eq!(header(&r, "accept-encoding"), Some("identity"));
    assert_eq!(header(&r, "connection"), Some("close"));
    assert_eq!(
        header(&r, "content-length"),
        None,
        "a GET with no body has none"
    );
    assert_eq!(header(&r, "content-type"), None);
    assert_eq!(header(&r, "authorization"), None);
    assert_eq!(r.body, None);
}

#[test]
fn a_json_body_gets_a_content_type_and_a_length() {
    let w = world();
    let r = req(&w, 11, None).unwrap(); // PUT /attendances/{{new-1}} {"isAttending": true}
    assert_eq!(r.method, "PUT");
    let new1 = w.labels.uuid_of("new-1").unwrap();
    assert_eq!(r.target, format!("/attendances/{new1}"));
    assert_eq!(header(&r, "content-type"), Some("application/json"));
    let body = r.body.as_ref().unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(body).unwrap(),
        serde_json::json!({"isAttending": true})
    );
    assert_eq!(
        header(&r, "content-length"),
        Some(body.len().to_string().as_str())
    );
}

#[test]
fn a_token_is_a_bearer_header() {
    let w = world();
    let r = req(&w, 3, Some("abc.def")).unwrap();
    assert_eq!(header(&r, "authorization"), Some("Bearer abc.def"));
}

#[test]
fn a_patch_with_no_body_has_a_zero_length_like_urllib_sent() {
    let w = world();
    let r = req(&w, 128, None).unwrap(); // PATCH /offices with Origin
    assert_eq!(r.method, "PATCH");
    assert_eq!(header(&r, "content-length"), Some("0"));
    assert_eq!(header(&r, "origin"), Some("http://localhost:3000"));
    // a preflight (OPTIONS) has none
    let r = req(&w, 122, None).unwrap();
    assert_eq!(header(&r, "content-length"), None);
    assert_eq!(header(&r, "access-control-request-method"), Some("PUT"));
}

#[test]
fn the_raw_style_sends_only_what_was_recorded() {
    let w = world();
    // 137: an empty body is sent with a zero length; the raw style adds no Accept-Encoding
    let r = req(&w, 137, None).unwrap();
    assert_eq!(r.body, Some(Vec::new()));
    assert_eq!(header(&r, "content-length"), Some("0"));
    assert_eq!(header(&r, "accept-encoding"), None);
    assert_eq!(
        header(&r, "content-type"),
        Some("application/json"),
        "recorded, not added"
    );
    // 131: no Content-Type recorded, none added for the raw style
    let r = req(&w, 131, None).unwrap();
    assert_eq!(header(&r, "content-type"), None);
    assert!(r.body.is_some());
    // 143 (a GET in a raw-style folder but with no body): no length
    let r = req(&w, 143, None).unwrap();
    assert_eq!(r.body, None);
    assert_eq!(header(&r, "content-length"), None);
    // 142: ISO-8859-1 bytes go out as bytes
    let r = req(&w, 142, None).unwrap();
    assert!(
        r.body.as_ref().unwrap().contains(&0xf6),
        "the byte of an o with a diaeresis"
    );
}

#[test]
fn step_159_sends_the_dashes_of_the_uuid_encoded() {
    let w = world();
    let r = req(&w, 159, None).unwrap();
    let uuid = w.labels.uuid_of("office:Rotterdam").unwrap();
    assert_eq!(r.target, format!("/offices/{}", uuid.replace('-', "%2D")));
    assert!(!r.target.contains('-'));
}

#[test]
fn slack_steps_are_signed_over_the_wire_body() {
    let w = world();
    for (n, variant) in [
        (83, SlackVariant::Valid),
        (88, SlackVariant::WrongSecret),
        (89, SlackVariant::StaleTimestamp),
        (90, SlackVariant::Valid),
    ] {
        let r = req(&w, n, None).unwrap();
        let body = r.body.as_ref().unwrap();
        let signed = slack::sign(&w.m.slack, variant, body, NOW).unwrap();
        assert_eq!(
            header(&r, "x-slack-request-timestamp"),
            Some(signed.timestamp.as_str()),
            "step {n}"
        );
        assert_eq!(
            header(&r, "x-slack-signature"),
            Some(signed.signature.as_str()),
            "step {n}"
        );
        assert_eq!(
            header(&r, "content-type"),
            Some("application/x-www-form-urlencoded")
        );
        assert!(!r.headers.iter().any(|(_, v)| v == "<computed>"));
    }
    let r83 = req(&w, 83, None).unwrap();
    let text = String::from_utf8(r83.body.unwrap()).unwrap();
    assert!(
        text.starts_with("payload=%7B%22callback_id%22%3A%20%22"),
        "{text}"
    );
    assert!(!text.contains('{') && !text.contains(' ') && !text.contains('"'));
    // step 90 is `foo=bar`, sent unchanged but still signed
    let r90 = req(&w, 90, None).unwrap();
    assert_eq!(r90.body, Some(b"foo=bar".to_vec()));
    assert!(header(&r90, "x-slack-signature").is_some());
    // 88 and 89 carry the same body as 87's kind but 89 is stale
    assert_eq!(
        header(&req(&w, 89, None).unwrap(), "x-slack-request-timestamp"),
        Some((NOW - 600).to_string().as_str())
    );
}

#[test]
fn a_computed_header_that_nothing_computes_is_refused() {
    let mut w = world();
    // step 83 without its Slack variant: nothing may fill `<computed>`
    let meta = w.m.steps.iter_mut().find(|s| s.step == 83).unwrap();
    meta.slack = None;
    assert!(matches!(req(&w, 83, None), Err(BuildError::Computed(_))));
}

#[test]
fn an_unbound_label_is_named_and_an_observe_step_has_no_request() {
    let sc = Scenario::load(&golden_dir()).unwrap();
    let m = Manifest::load(&manifest_path()).unwrap();
    let labels = Labels::new(m.pinned_day, 4);
    let ctx = BuildContext {
        host: "h:1",
        token: None,
        slack: &m.slack,
        now: NOW,
    };
    let err = build(sc.step(157).unwrap(), m.step(157).unwrap(), &labels, &ctx).unwrap_err();
    assert!(matches!(err, BuildError::Unbound(_)), "{err:?}");
    let w = world();
    assert_eq!(req(&w, 105, None), Err(BuildError::NoRequest));
}

/// The recomputed `Content-Length` is the recorded one on every step that recorded one, and no
/// body of the raw form holds a label or a relative date the builder would have to resolve.
#[test]
fn recomputed_lengths_equal_the_recorded_ones_on_every_step() {
    let w = world();
    let rel = Regex::new(r"\bD[+-][0-9]+\b").unwrap();
    let mut checked = 0;
    for s in &w.sc.steps {
        let Some(request) = &s.request else { continue };
        let built = req(&w, s.n, None).unwrap_or_else(|e| panic!("step {}: {e}", s.n));
        if let Some(recorded) = request.headers.get("Content-Length") {
            assert_eq!(
                header(&built, "content-length"),
                Some(recorded.as_str()),
                "step {}",
                s.n
            );
            checked += 1;
        }
        // never two: the recorded one is dropped, the computed one sent
        let lengths = built
            .headers
            .iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case("content-length"))
            .count();
        assert!(lengths <= 1, "step {}: two Content-Length headers", s.n);
        if let Body::Bytes(b) = &request.body {
            let text: String = b.iter().map(|&c| char::from(c)).collect();
            assert!(
                !text.contains("{{") && !rel.is_match(&text),
                "step {}: a raw body holds a label",
                s.n
            );
        }
        // the whole request encodes: no space or line break in the target or a header
        encode(&built).unwrap_or_else(|e| panic!("step {}: {e}", s.n));
    }
    assert!(checked >= 18, "{checked}");
}

//! U-00a platform behaviour against the golden data (A-01, CORS) and the legacy rules.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use common::*;
use reqwest::Method;
use serde_json::{Map, Value, json};

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap()
}

/// Status, main content type (charset masked by `parity.md`), body and CORS headers.
async fn observe(base: &str, method: &str, path: &str, headers: &Value) -> Value {
    let mut req = client().request(
        Method::from_bytes(method.as_bytes()).unwrap(),
        format!("{base}{path}"),
    );
    if let Some(h) = headers.as_object() {
        for (k, v) in h {
            req = req.header(k, v.as_str().unwrap());
        }
    }
    let res = req.send().await.unwrap();
    let status = res.status().as_u16();
    let ctype = res
        .headers()
        .get("content-type")
        .map(|v| {
            v.to_str()
                .unwrap()
                .split(';')
                .next()
                .unwrap()
                .trim()
                .to_string()
        })
        .unwrap_or_default();
    let mut cors = Map::new();
    for (k, v) in res.headers() {
        let k = k.as_str().to_ascii_lowercase();
        if k.starts_with("access-control-") || k == "vary" || k == "allow" {
            cors.insert(k, json!(v.to_str().unwrap()));
        }
    }
    let text = res.text().await.unwrap();
    json!({"status": status, "contentType": ctype, "body": if text.is_empty() { Value::Null } else { json!(text) }, "corsHeaders": cors})
}

fn main_type(v: &Value) -> String {
    v.as_str()
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_string()
}

#[tokio::test]
async fn a01_health_check_matches_golden() {
    let base = spawn(state(&spa_root("health"))).await;
    let got = observe(&base, "GET", "/health-check", &json!({})).await;
    let exp = golden("A-01/expected/001-health.json");
    assert_eq!(got["status"], exp["status"]);
    assert_eq!(
        got["contentType"].as_str().unwrap(),
        main_type(&exp["contentType"])
    );
    assert_eq!(got["body"], exp["body"]);
}

/// Steps 122-129. 127 needs U-00c's 401: until then only its CORS headers are compared.
#[tokio::test]
async fn cors_matches_golden() {
    let base = spawn(state(&spa_root("cors"))).await;
    let steps = [
        "122-preflight-put-allowed",
        "123-preflight-delete-allowed",
        "124-preflight-patch-refused",
        "125-preflight-header-refused",
        "126-get-health-with-origin",
        "127-get-offices-with-origin-no-token",
        "128-patch-offices-with-origin",
        "129-get-health-no-origin",
    ];
    for step in steps {
        let inp = golden(&format!("CORS/inputs/{step}.json"));
        let exp = golden(&format!("CORS/expected/{step}.json"));
        let got = observe(
            &base,
            inp["method"].as_str().unwrap(),
            inp["path"].as_str().unwrap(),
            &inp["headers"],
        )
        .await;
        assert_eq!(
            got["corsHeaders"], exp["corsHeaders"],
            "{step}: CORS headers"
        );
        if step.starts_with("127") {
            continue; // status and body come with U-00c (401 on /offices)
        }
        assert_eq!(got["status"], exp["status"], "{step}: status");
        assert_eq!(
            got["contentType"].as_str().unwrap(),
            main_type(&exp["contentType"]),
            "{step}: content type"
        );
        assert_eq!(got["body"], exp["body"], "{step}: body");
    }
}

#[tokio::test]
async fn spa_serves_index_assets_and_fallback() {
    let base = spawn(state(&spa_root("spa"))).await;
    let c = client();
    let root = c.get(format!("{base}/")).send().await.unwrap();
    assert_eq!(root.status(), 200);
    assert_eq!(root.text().await.unwrap(), "<html>index</html>");
    let asset = c.get(format!("{base}/assets/app.js")).send().await.unwrap();
    assert_eq!(asset.status(), 200);
    assert_eq!(asset.text().await.unwrap(), "console.log(1)");
    let deep = c.get(format!("{base}/whoisjoining")).send().await.unwrap();
    assert_eq!(
        deep.status(),
        200,
        "unknown paths serve the SPA index with 200, not 404"
    );
    assert_eq!(deep.text().await.unwrap(), "<html>index</html>");
}

#[tokio::test]
async fn unhandled_shape_is_status_and_message_as_text() {
    use axum::body::to_bytes;
    let res = chef::http::errors::unhandled(axum::http::StatusCode::INTERNAL_SERVER_ERROR, "boom");
    assert_eq!(res.status(), 500);
    assert_eq!(res.headers()["content-type"], "text/plain; charset=UTF-8");
    let body = to_bytes(res.into_body(), 1024).await.unwrap();
    assert_eq!(&body[..], b"boom");
}

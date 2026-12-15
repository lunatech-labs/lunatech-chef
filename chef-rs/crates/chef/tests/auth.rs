//! U-00c: authentication and guards, against the legacy tests (`KeycloakJwtAuthTest.kt`,
//! `KeycloakAuthTest.kt`, `SecuredRoutesTest.kt`), the library rules read in the legacy classpath,
//! and the golden 401/403 shapes. Keycloak is a fake JWKS on port 0; nothing leaves the machine.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use axum::Router;
use axum::extract::State;
use axum::routing::get;
use chef::domain::clock::FixedClock;
use chef::http::auth::{AdminOnly, AdminOnlyWrites, Principal};
use chef::integrations::keycloak::KeycloakVerifier;
use chef::{AppState, app_with_routes};
use chrono::{DateTime, Utc};
use common::*;
use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::Mutex;

const ISSUER: &str = "http://keycloak.test/realms/lunatech";
const CLIENT: &str = "lunachef";

fn now() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-12-14T12:00:00Z")
        .unwrap()
        .with_timezone(&Utc)
}

fn keys() -> Value {
    serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/keys/jwk-public.json"
        ))
        .unwrap(),
    )
    .unwrap()
}

/// Private keys as DER (PKCS#1 for RSA, PKCS#8 for EC): jsonwebtoken's PEM support is a feature we
/// do not enable.
fn der(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/keys/{name}.der",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

fn jwk(name: &str, kid: &str, alg: Option<&str>) -> Value {
    let mut k = keys()[name].clone();
    k["kid"] = json!(kid);
    if let Some(a) = alg {
        k["alg"] = json!(a);
    }
    k
}

/// What the fake JWKS endpoint answers.
#[derive(Clone)]
enum Jwks {
    Keys(Value),
    Status(u16),
    NotJson,
}

#[derive(Clone)]
struct Fake {
    answer: Arc<Mutex<Jwks>>,
    fetches: Arc<AtomicUsize>,
}

async fn spawn_jwks(answer: Jwks) -> (String, Fake) {
    let fake = Fake {
        answer: Arc::new(Mutex::new(answer)),
        fetches: Arc::new(AtomicUsize::new(0)),
    };
    let f = fake.clone();
    let app = Router::new().route(
        "/certs",
        get(move || {
            let f = f.clone();
            async move {
                f.fetches.fetch_add(1, Ordering::SeqCst);
                match f.answer.lock().await.clone() {
                    Jwks::Keys(v) => (axum::http::StatusCode::OK, v.to_string()),
                    Jwks::Status(s) => (
                        axum::http::StatusCode::from_u16(s).unwrap(),
                        "{}".to_string(),
                    ),
                    Jwks::NotJson => (axum::http::StatusCode::OK, "<html>".to_string()),
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}/certs"), fake)
}

fn standard_jwks() -> Jwks {
    Jwks::Keys(
        json!({"keys": [jwk("rsa2048", "rsa", None), jwk("ec256", "ec", None), jwk("ec384", "ec384", None), jwk("rsa1024", "small", None)]}),
    )
}

fn claims(email: &str) -> Value {
    let t = now().timestamp();
    json!({"iss": ISSUER, "aud": CLIENT, "exp": t + 300, "iat": t - 10, "email": email, "email_verified": true})
}

fn sign_with(alg: Algorithm, key: &str, kid: Option<&str>, c: &Value) -> String {
    let mut h = Header::new(alg);
    h.kid = kid.map(str::to_string);
    let k = if key.starts_with("rsa") {
        EncodingKey::from_rsa_der(&der(key))
    } else {
        EncodingKey::from_ec_der(&der(key))
    };
    encode(&h, c, &k).unwrap()
}

fn sign(c: &Value) -> String {
    sign_with(Algorithm::RS256, "rsa2048", Some("rsa"), c)
}

async fn who(State(_): State<AppState>, p: Principal) -> String {
    format!(
        "{}|{}|{}",
        p.email,
        p.is_admin,
        p.user
            .map(|u| format!("{}:{}:{:?}", u.name, u.is_deleted, u.office_uuid))
            .unwrap_or_else(|| "none".into())
    )
}

async fn writes(_: AdminOnlyWrites) -> &'static str {
    "write-ok"
}

async fn admin(_: AdminOnly) -> &'static str {
    "admin-ok"
}

/// Test-only routes at the golden paths, so golden shapes replay as they were captured.
fn routes() -> Router<AppState> {
    Router::new()
        .route("/t/any", get(who))
        .route("/t/admin", get(admin))
        .route(
            "/offices",
            get(writes).post(writes).put(writes).delete(writes),
        )
        .route("/me", get(who))
        .route("/schedulesWithMenusInfo", get(who))
        .route("/users", get(who))
        .route("/reports", get(admin))
        .route("/attendances/{uuid}", axum::routing::put(who))
}

async fn server(pool: PgPool, jwks_url: &str) -> String {
    let mut s = state(&std::env::temp_dir());
    s.pool = pool;
    s.clock = Arc::new(FixedClock(now()));
    s.verifier = Arc::new(KeycloakVerifier::new(jwks_url, ISSUER, CLIENT));
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let app = app_with_routes(s, routes());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{addr}")
}

async fn call(base: &str, method: &str, path: &str, auth: Option<&str>) -> (u16, String, String) {
    let mut r = reqwest::Client::new().request(
        reqwest::Method::from_bytes(method.as_bytes()).unwrap(),
        format!("{base}{path}"),
    );
    if let Some(a) = auth {
        r = r.header("Authorization", a);
    }
    let res = r.send().await.unwrap();
    let status = res.status().as_u16();
    let ct = res
        .headers()
        .get("content-type")
        .map(|v| v.to_str().unwrap().to_string())
        .unwrap_or_default();
    (status, ct, res.text().await.unwrap())
}

async fn bearer(base: &str, token: &str) -> (u16, String) {
    let (s, _, b) = call(base, "GET", "/t/any", Some(&format!("Bearer {token}"))).await;
    (s, b)
}

async fn setup(pool: &PgPool) -> (String, Fake) {
    apply_legacy_schema(pool).await;
    let (url, fake) = spawn_jwks(standard_jwks()).await;
    (server(pool.clone(), &url).await, fake)
}

const UNAUTH: (u16, &str) = (401, "Token is not valid or has expired");

// ---- KeycloakJwtAuthTest

#[sqlx::test(migrations = false)]
async fn accepts_a_valid_token_and_rejects_the_legacy_cases(pool: PgPool) {
    let (base, _) = setup(&pool).await;
    assert_eq!(
        bearer(&base, &sign(&claims("ok@lunatech.nl"))).await,
        (200, "ok@lunatech.nl|false|none".into())
    );
    let (s, _, b) = call(&base, "GET", "/t/any", None).await;
    assert_eq!((s, b.as_str()), UNAUTH, "no token");
    let mut c = claims("x@lunatech.nl");
    c["exp"] = json!(now().timestamp() - 1);
    assert_eq!(
        bearer(&base, &sign(&c)).await,
        (401, UNAUTH.1.into()),
        "expired"
    );
    let mut c = claims("x@lunatech.nl");
    c["aud"] = json!("other-client");
    assert_eq!(bearer(&base, &sign(&c)).await.0, 401, "other client");
    let mut c = claims("x@lunatech.nl");
    c.as_object_mut().unwrap().remove("aud");
    assert_eq!(bearer(&base, &sign(&c)).await.0, 401, "no audience");
    let mut c = claims("x@lunatech.nl");
    c["iss"] = json!("https://evil.example");
    assert_eq!(bearer(&base, &sign(&c)).await.0, 401, "other issuer");
    let mut c = claims("x@lunatech.nl");
    c.as_object_mut().unwrap().remove("iss");
    assert_eq!(bearer(&base, &sign(&c)).await.0, 401, "no issuer");
    let mut c = claims("x@lunatech.nl");
    c["email_verified"] = json!(false);
    assert_eq!(bearer(&base, &sign(&c)).await.0, 401, "email not verified");
}

#[sqlx::test(migrations = false)]
async fn time_claims_against_the_injected_clock(pool: PgPool) {
    let (base, _) = setup(&pool).await;
    let t = now().timestamp();
    for (claim, value, expected) in [
        ("exp", json!(t), 401),
        ("exp", json!(t + 1), 200),
        ("exp", json!(t as f64 + 1.5), 200),
        ("exp", json!(format!("{}", t + 100)), 401),
        ("exp", json!(null), 401),
        ("nbf", json!(t + 1), 401),
        ("nbf", json!(t), 200),
        ("iat", json!(t + 1), 401),
        ("iat", json!(t), 200),
    ] {
        let mut c = claims("time@lunatech.nl");
        c[claim] = value.clone();
        assert_eq!(
            bearer(&base, &sign(&c)).await.0,
            expected,
            "{claim}={value}"
        );
    }
    let mut c = claims("time@lunatech.nl");
    c.as_object_mut().unwrap().remove("exp");
    assert_eq!(
        bearer(&base, &sign(&c)).await.0,
        401,
        "exp required (accepted difference)"
    );
}

#[sqlx::test(migrations = false)]
async fn issuer_and_audience_forms(pool: PgPool) {
    let (base, _) = setup(&pool).await;
    for (claim, value, expected) in [
        ("iss", json!([ISSUER]), 401),
        ("iss", json!(5), 401),
        ("aud", json!(["account", CLIENT]), 200),
        ("aud", json!([1, CLIENT]), 200),
        ("aud", json!([]), 401),
        ("aud", json!({"a": CLIENT}), 401),
    ] {
        let mut c = claims("aud@lunatech.nl");
        c[claim] = value.clone();
        assert_eq!(
            bearer(&base, &sign(&c)).await.0,
            expected,
            "{claim}={value}"
        );
    }
}

// ---- KeycloakAuthTest: principal, roles, user lookup

#[sqlx::test(migrations = false)]
async fn principal_roles_and_user_lookup(pool: PgPool) {
    let (base, _) = setup(&pool).await;
    sqlx::query("INSERT INTO users (uuid, name, email_address, office_uuid, is_deleted) VALUES ($1, 'Known', 'known@lunatech.nl', NULL, false), ($2, 'Gone', 'gone@lunatech.nl', NULL, true)")
        .bind(uuid::Uuid::from_u128(1))
        .bind(uuid::Uuid::from_u128(2))
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        bearer(&base, &sign(&claims("known@lunatech.nl"))).await.1,
        "known@lunatech.nl|false|Known:false:None"
    );
    assert_eq!(
        bearer(&base, &sign(&claims("gone@lunatech.nl"))).await.1,
        "gone@lunatech.nl|false|Gone:true:None",
        "D-1-17: a deleted user is still found"
    );
    assert_eq!(
        bearer(&base, &sign(&claims("KNOWN@lunatech.nl"))).await.1,
        "KNOWN@lunatech.nl|false|none",
        "exact, case-sensitive"
    );
    let mut c = claims("adm@lunatech.nl");
    c["roles"] = json!(["admin"]);
    assert_eq!(
        bearer(&base, &sign(&c)).await.1,
        "adm@lunatech.nl|true|none"
    );
    c["roles"] = json!(["admin", 1, true, null]);
    assert_eq!(
        bearer(&base, &sign(&c)).await.1,
        "adm@lunatech.nl|true|none",
        "coerced elements"
    );
    c["roles"] = json!(["admin", ["x"]]);
    assert_eq!(
        bearer(&base, &sign(&c)).await.1,
        "adm@lunatech.nl|false|none",
        "nested array empties the list"
    );
    c["roles"] = json!("admin");
    assert_eq!(
        bearer(&base, &sign(&c)).await.1,
        "adm@lunatech.nl|false|none",
        "wrong type"
    );
    let mut c = claims("e@lunatech.nl");
    c["email"] = json!(5);
    assert_eq!(
        bearer(&base, &sign(&c)).await.0,
        401,
        "email must be a string"
    );
    let mut c = claims("e@lunatech.nl");
    c["email_verified"] = json!("true");
    assert_eq!(
        bearer(&base, &sign(&c)).await.0,
        401,
        "email_verified must be JSON true"
    );
}

#[tokio::test]
async fn database_failure_is_an_empty_401() {
    let (url, _) = spawn_jwks(standard_jwks()).await;
    let dead = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(std::time::Duration::from_millis(200))
        .connect_lazy_with(
            sqlx::postgres::PgConnectOptions::new()
                .host("127.0.0.1")
                .port(1),
        );
    let base = server(dead, &url).await;
    let (s, ct, b) = call(
        &base,
        "GET",
        "/t/any",
        Some(&format!("Bearer {}", sign(&claims("db@lunatech.nl")))),
    )
    .await;
    assert_eq!((s, ct.as_str(), b.as_str()), (401, "", ""));
}

// ---- Algorithms and keys

#[sqlx::test(migrations = false)]
async fn algorithm_whitelist(pool: PgPool) {
    apply_legacy_schema(&pool).await;
    let jwks = json!({"keys": [
        jwk("rsa2048", "rsa", None), jwk("rsa2048", "rs384", Some("RS384")), jwk("rsa2048", "ps256", Some("PS256")),
        jwk("ec256", "ec", None), jwk("ec384", "ec384", None), jwk("rsa1024", "small", None)
    ]});
    let (url, _) = spawn_jwks(Jwks::Keys(jwks)).await;
    let base = server(pool, &url).await;
    let c = claims("alg@lunatech.nl");
    assert_eq!(
        bearer(
            &base,
            &sign_with(Algorithm::RS256, "rsa2048", Some("rsa"), &c)
        )
        .await
        .0,
        200,
        "RS256"
    );
    assert_eq!(
        bearer(
            &base,
            &sign_with(Algorithm::RS384, "rsa2048", Some("rs384"), &c)
        )
        .await
        .0,
        200,
        "RS384 from JWK alg"
    );
    assert_eq!(
        bearer(&base, &sign_with(Algorithm::ES256, "ec256", Some("ec"), &c))
            .await
            .0,
        200,
        "ES256 from curve"
    );
    assert_eq!(
        bearer(
            &base,
            &sign_with(Algorithm::ES384, "ec384", Some("ec384"), &c)
        )
        .await
        .0,
        200,
        "ES384 from curve"
    );
    assert_eq!(
        bearer(
            &base,
            &sign_with(Algorithm::PS256, "rsa2048", Some("ps256"), &c)
        )
        .await
        .0,
        401,
        "PS256 not in Ktor's table"
    );
    assert_eq!(
        bearer(
            &base,
            &sign_with(Algorithm::RS384, "rsa2048", Some("rsa"), &c)
        )
        .await
        .0,
        401,
        "header alg must match the JWK"
    );
    // aws-lc will not even sign with a 1024-bit key: this token was signed with the openssl CLI
    // (fixtures/keys/rsa1024-rs256.jwt, valid for the fixed test clock).
    let small = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/keys/rsa1024-rs256.jwt"
    ))
    .unwrap();
    assert_eq!(
        bearer(&base, small.trim()).await.0,
        401,
        "RSA < 2048 (accepted difference)"
    );
    let hs = encode(
        &{
            let mut h = Header::new(Algorithm::HS256);
            h.kid = Some("rsa".into());
            h
        },
        &c,
        &EncodingKey::from_secret(b"k").unwrap(),
    )
    .unwrap();
    assert_eq!(bearer(&base, &hs).await.0, 401, "HS256");
}

#[sqlx::test(migrations = false)]
async fn missing_kid_uses_a_single_key_jwks(pool: PgPool) {
    apply_legacy_schema(&pool).await;
    let (url, _) = spawn_jwks(Jwks::Keys(json!({"keys": [jwk("rsa2048", "only", None)]}))).await;
    let base = server(pool.clone(), &url).await;
    assert_eq!(
        bearer(
            &base,
            &sign_with(Algorithm::RS256, "rsa2048", None, &claims("k@lunatech.nl"))
        )
        .await
        .0,
        200
    );
    let (url2, _) = spawn_jwks(standard_jwks()).await;
    let base2 = server(pool, &url2).await;
    assert_eq!(
        bearer(
            &base2,
            &sign_with(Algorithm::RS256, "rsa2048", None, &claims("k@lunatech.nl"))
        )
        .await
        .0,
        401,
        "several keys: no match"
    );
}

// ---- JWKS fetch, cache and rate limit

#[sqlx::test(migrations = false)]
async fn jwks_failures_are_500_with_the_ktor_text(pool: PgPool) {
    apply_legacy_schema(&pool).await;
    for answer in [
        Jwks::Status(503),
        Jwks::NotJson,
        Jwks::Keys(json!({"keys": [{"kid": "rsa", "n": "x", "e": "AQAB"}]})),
    ] {
        let (url, _) = spawn_jwks(answer).await;
        let base = server(pool.clone(), &url).await;
        let (s, ct, b) = call(
            &base,
            "GET",
            "/t/any",
            Some(&format!("Bearer {}", sign(&claims("f@lunatech.nl")))),
        )
        .await;
        assert_eq!(
            (s, b.as_str()),
            (
                500,
                "Failed to resolve a JWT signing key from the JWK provider"
            )
        );
        assert!(ct.starts_with("text/plain"));
    }
    let base = server(pool.clone(), "http://127.0.0.1:1/certs").await;
    assert_eq!(
        bearer(&base, &sign(&claims("f@lunatech.nl"))).await.0,
        500,
        "connection refused"
    );
    let (url, _) = spawn_jwks(Jwks::Keys(json!({"keys": []}))).await;
    let base = server(pool, &url).await;
    assert_eq!(
        bearer(&base, &sign(&claims("f@lunatech.nl"))).await.0,
        401,
        "no keys: rejected"
    );
}

#[sqlx::test(migrations = false)]
async fn cache_refetch_and_rate_bucket(pool: PgPool) {
    let (base, fake) = setup(&pool).await;
    let good = sign(&claims("c@lunatech.nl"));
    for _ in 0..3 {
        assert_eq!(bearer(&base, &good).await.0, 200);
    }
    assert_eq!(
        fake.fetches.load(Ordering::SeqCst),
        1,
        "a cached key is not refetched"
    );
    // The first miss used 1 of 10 tokens. 9 unknown kids: refetch each time, then 401.
    for i in 0..9 {
        let t = sign_with(
            Algorithm::RS256,
            "rsa2048",
            Some(&format!("unknown-{i}")),
            &claims("c@lunatech.nl"),
        );
        assert_eq!(bearer(&base, &t).await.0, 401, "unknown kid {i}");
    }
    assert_eq!(fake.fetches.load(Ordering::SeqCst), 10);
    let t = sign_with(
        Algorithm::RS256,
        "rsa2048",
        Some("unknown-x"),
        &claims("c@lunatech.nl"),
    );
    assert_eq!(
        bearer(&base, &t).await,
        (
            500,
            "Failed to resolve a JWT signing key from the JWK provider".into()
        ),
        "bucket empty"
    );
    assert_eq!(
        bearer(&base, &good).await.0,
        200,
        "cached keys still work with an empty bucket"
    );
    // A newly published key is found by the refetch on its kid.
    *fake.answer.lock().await =
        Jwks::Keys(json!({"keys": [jwk("rsa2048", "rsa", None), jwk("ec256", "rotated", None)]}));
    let (base2, fake2) = setup_shared(&pool, fake.clone()).await;
    let _ = fake2;
    let rotated = sign_with(
        Algorithm::ES256,
        "ec256",
        Some("rotated"),
        &claims("c@lunatech.nl"),
    );
    assert_eq!(bearer(&base2, &rotated).await.0, 200);
}

async fn setup_shared(pool: &PgPool, fake: Fake) -> (String, Fake) {
    // A fresh verifier (fresh bucket) on the same fake JWKS.
    let f = fake.clone();
    let app = Router::new().route(
        "/certs",
        get(move || {
            let f = f.clone();
            async move {
                f.fetches.fetch_add(1, Ordering::SeqCst);
                match f.answer.lock().await.clone() {
                    Jwks::Keys(v) => (axum::http::StatusCode::OK, v.to_string()),
                    _ => (axum::http::StatusCode::INTERNAL_SERVER_ERROR, String::new()),
                }
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (
        server(pool.clone(), &format!("http://{addr}/certs")).await,
        fake,
    )
}

// ---- Header grammar

#[sqlx::test(migrations = false)]
async fn authorization_header_grammar(pool: PgPool) {
    let (base, _) = setup(&pool).await;
    let t = sign(&claims("h@lunatech.nl"));
    for (header, expected) in [
        (format!("Bearer {t}"), 200),
        (format!("bearer {t}"), 200),
        (format!("BEARER {t}"), 200),
        (format!("  Bearer   {t}"), 200),
        (format!("Bearer\t{t}"), 401),
        (format!("Bearer {t} extra"), 401),
        (format!("Basic {t}"), 401),
        ("Bearer".to_string(), 401),
    ] {
        let (s, _, _) = call(&base, "GET", "/t/any", Some(&header)).await;
        assert_eq!(s, expected, "{header:.30}");
    }
}

// ---- Guards (SecuredRoutesTest semantics) and golden shapes

#[sqlx::test(migrations = false)]
async fn guards_order_and_golden_shapes(pool: PgPool) {
    let (base, _) = setup(&pool).await;
    let normal = format!("Bearer {}", sign(&claims("normal.user@lunatech.nl")));
    let mut c = claims("admin.user@lunatech.nl");
    c["roles"] = json!(["admin"]);
    let adm = format!("Bearer {}", sign(&c));

    // adminOnlyWrites: GET for any user, other methods admin only; 401 before 403.
    assert_eq!(call(&base, "GET", "/offices", Some(&normal)).await.0, 200);
    let exp = golden("A-04/expected/012-post-office-as-normal-forbidden.json");
    let (s, ct, b) = call(&base, "POST", "/offices", Some(&normal)).await;
    assert_eq!(json!(s), exp["status"]);
    assert_eq!(ct, exp["contentType"].as_str().unwrap());
    assert_eq!(json!(b), exp["body"]);
    for m in ["PUT", "DELETE"] {
        assert_eq!(
            call(&base, m, "/offices", Some(&normal)).await.0,
            403,
            "{m}"
        );
        assert_eq!(
            call(&base, m, "/offices", Some(&adm)).await.0,
            200,
            "{m} admin"
        );
        assert_eq!(
            call(&base, m, "/offices", None).await.0,
            401,
            "{m} anonymous: 401 before 403"
        );
    }
    // adminOnly
    assert_eq!(call(&base, "GET", "/t/admin", Some(&normal)).await.0, 403);
    assert_eq!(call(&base, "GET", "/t/admin", Some(&adm)).await.0, 200);
    assert_eq!(call(&base, "GET", "/t/admin", None).await.0, 401);

    // Golden 401 shapes: A-03 steps 002 and 007-011 (anonymous), 006 (unverified email).
    for step in [
        "002-me-no-token",
        "007-anonymous-offices",
        "008-anonymous-schedulesWithMenusInfo",
        "009-anonymous-users",
        "010-anonymous-reports",
        "011-anonymous-put-attendance",
    ] {
        let inp = golden(&format!("A-03/inputs/{step}.json"));
        let exp = golden(&format!("A-03/expected/{step}.json"));
        let path = inp["path"]
            .as_str()
            .unwrap()
            .replace("{{new-1}}", "00000000-0000-0000-0000-000000000001");
        let path = if path.contains("{{") {
            "/attendances/00000000-0000-0000-0000-000000000001".to_string()
        } else {
            path
        };
        let (s, ct, b) = call(&base, inp["method"].as_str().unwrap(), &path, None).await;
        assert_eq!(json!(s), exp["status"], "{step}");
        assert_eq!(ct, exp["contentType"].as_str().unwrap(), "{step}");
        assert_eq!(json!(b), exp["body"], "{step}");
    }
    let mut c = claims("unverified.user@lunatech.nl");
    c["email_verified"] = json!(false);
    let exp = golden("A-03/expected/006-me-unverified-email.json");
    let (s, ct, b) = call(&base, "GET", "/me", Some(&format!("Bearer {}", sign(&c)))).await;
    assert_eq!(
        (json!(s), ct.as_str(), json!(b)),
        (
            exp["status"].clone(),
            exp["contentType"].as_str().unwrap(),
            exp["body"].clone()
        )
    );
}

/// CORS step 127 in full now that the 401 exists: anonymous GET /offices with an Origin.
#[sqlx::test(migrations = false)]
async fn cors_step_127_complete(pool: PgPool) {
    let (base, _) = setup(&pool).await;
    let exp = golden("CORS/expected/127-get-offices-with-origin-no-token.json");
    let res = reqwest::Client::new()
        .get(format!("{base}/offices"))
        .header("Origin", "http://localhost:3000")
        .send()
        .await
        .unwrap();
    assert_eq!(json!(res.status().as_u16()), exp["status"]);
    assert_eq!(res.headers()["access-control-allow-origin"], "*");
    assert_eq!(
        res.headers()["content-type"].to_str().unwrap(),
        exp["contentType"].as_str().unwrap()
    );
    assert_eq!(json!(res.text().await.unwrap()), exp["body"]);
}

// ---- Second review: decode order, single-flight, JWKS shapes, headers

/// Concurrent misses on a cold cache wait for one load: one fetch, one bucket token, all 200
/// (Guava `cache.get(key, loader)`).
#[sqlx::test(migrations = false)]
async fn concurrent_cold_misses_share_one_load(pool: PgPool) {
    let (base, fake) = setup(&pool).await;
    let token = sign(&claims("burst@lunatech.nl"));
    let mut tasks = Vec::new();
    for _ in 0..15 {
        let (b, t) = (base.clone(), token.clone());
        tasks.push(tokio::spawn(async move { bearer(&b, &t).await.0 }));
    }
    for t in tasks {
        assert_eq!(t.await.unwrap(), 200);
    }
    assert_eq!(fake.fetches.load(Ordering::SeqCst), 1);
}

/// Ktor decodes the whole token before the key lookup: a malformed payload is a 401 even when the
/// bucket is empty, and it does not spend a token.
#[sqlx::test(migrations = false)]
async fn malformed_tokens_are_rejected_before_the_key_lookup(pool: PgPool) {
    let (base, fake) = setup(&pool).await;
    for i in 0..10 {
        let t = sign_with(
            Algorithm::RS256,
            "rsa2048",
            Some(&format!("drain-{i}")),
            &claims("d@lunatech.nl"),
        );
        assert_eq!(bearer(&base, &t).await.0, 401);
    }
    let fetched = fake.fetches.load(Ordering::SeqCst);
    let mut bad = claims("d@lunatech.nl");
    bad["exp"] = json!("x");
    let t = sign_with(
        Algorithm::RS256,
        "rsa2048",
        Some("unknown-after-drain"),
        &bad,
    );
    assert_eq!(
        bearer(&base, &t).await,
        (401, UNAUTH.1.into()),
        "decode error, not 500"
    );
    let mut bad = claims("d@lunatech.nl");
    bad["aud"] = json!([{"a": 1}]);
    let t = sign_with(
        Algorithm::RS256,
        "rsa2048",
        Some("unknown-after-drain"),
        &bad,
    );
    assert_eq!(bearer(&base, &t).await.0, 401);
    assert_eq!(
        fake.fetches.load(Ordering::SeqCst),
        fetched,
        "no fetch for undecodable tokens"
    );
    let t = sign_with(
        Algorithm::RS256,
        "rsa2048",
        Some("unknown-after-drain"),
        &claims("d@lunatech.nl"),
    );
    assert_eq!(
        bearer(&base, &t).await.0,
        500,
        "a decodable token on an unknown kid still needs the empty bucket"
    );
}

#[sqlx::test(migrations = false)]
async fn es256_header_on_an_rsa_key_is_rejected(pool: PgPool) {
    let (base, _) = setup(&pool).await;
    let t = sign_with(
        Algorithm::ES256,
        "ec256",
        Some("rsa"),
        &claims("m@lunatech.nl"),
    );
    assert_eq!(bearer(&base, &t).await.0, 401);
}

#[sqlx::test(migrations = false)]
async fn jwks_member_types(pool: PgPool) {
    apply_legacy_schema(&pool).await;
    // A member of the wrong JSON type: Java ClassCastException, swallowed by Ktor: empty 401.
    let (url, _) = spawn_jwks(Jwks::Keys(
        json!({"keys": [{"kty": "RSA", "kid": 5, "n": "x", "e": "AQAB"}]}),
    ))
    .await;
    let base = server(pool.clone(), &url).await;
    let (s, ct, b) = call(
        &base,
        "GET",
        "/t/any",
        Some(&format!("Bearer {}", sign(&claims("j@lunatech.nl")))),
    )
    .await;
    assert_eq!((s, ct.as_str(), b.as_str()), (401, "", ""));
    // No `keys` at all: no key found, a rejection with the challenge text.
    let (url, _) = spawn_jwks(Jwks::Keys(json!({}))).await;
    let base = server(pool, &url).await;
    assert_eq!(
        bearer(&base, &sign(&claims("j@lunatech.nl"))).await,
        (401, UNAUTH.1.into())
    );
}

#[tokio::test]
async fn database_failure_401_has_no_challenge_header() {
    let (url, _) = spawn_jwks(standard_jwks()).await;
    let dead = sqlx::postgres::PgPoolOptions::new()
        .acquire_timeout(std::time::Duration::from_millis(200))
        .connect_lazy_with(
            sqlx::postgres::PgConnectOptions::new()
                .host("127.0.0.1")
                .port(1),
        );
    let base = server(dead, &url).await;
    let res = reqwest::Client::new()
        .get(format!("{base}/t/any"))
        .header(
            "Authorization",
            format!("Bearer {}", sign(&claims("db@lunatech.nl"))),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 401);
    assert!(res.headers().get("www-authenticate").is_none());
    assert!(res.headers().get("content-type").is_none());
}

/// CORS step 127, every CORS-related header compared with the golden file.
#[sqlx::test(migrations = false)]
async fn cors_step_127_all_headers(pool: PgPool) {
    let (base, _) = setup(&pool).await;
    let exp = golden("CORS/expected/127-get-offices-with-origin-no-token.json");
    let res = reqwest::Client::new()
        .get(format!("{base}/offices"))
        .header("Origin", "http://localhost:3000")
        .send()
        .await
        .unwrap();
    let mut cors = serde_json::Map::new();
    for (k, v) in res.headers() {
        let k = k.as_str().to_ascii_lowercase();
        if k.starts_with("access-control-") || k == "vary" || k == "allow" {
            cors.insert(k, json!(v.to_str().unwrap()));
        }
    }
    assert_eq!(Value::Object(cors), exp["corsHeaders"]);
    assert_eq!(json!(res.status().as_u16()), exp["status"]);
}

/// A burst on an unknown kid waits for one load and shares its failure: one fetch, one token.
#[sqlx::test(migrations = false)]
async fn concurrent_unknown_kid_shares_one_failed_load(pool: PgPool) {
    let (base, fake) = setup(&pool).await;
    let ghost = sign_with(
        Algorithm::RS256,
        "rsa2048",
        Some("ghost"),
        &claims("g@lunatech.nl"),
    );
    let mut tasks = Vec::new();
    for _ in 0..15 {
        let (b, t) = (base.clone(), ghost.clone());
        tasks.push(tokio::spawn(async move { bearer(&b, &t).await.0 }));
    }
    for t in tasks {
        assert_eq!(t.await.unwrap(), 401);
    }
    assert_eq!(fake.fetches.load(Ordering::SeqCst), 1);
    // 9 tokens are left: a real key still loads.
    assert_eq!(bearer(&base, &sign(&claims("g@lunatech.nl"))).await.0, 200);
}

/// A JWKS body that is valid JSON but not an object is a read error: 500.
#[sqlx::test(migrations = false)]
async fn jwks_body_not_an_object_is_a_provider_failure(pool: PgPool) {
    apply_legacy_schema(&pool).await;
    let (url, _) = spawn_jwks(Jwks::Keys(json!([]))).await;
    let base = server(pool, &url).await;
    assert_eq!(bearer(&base, &sign(&claims("o@lunatech.nl"))).await.0, 500);
}

/// An empty `keys` on a refetch does not replace the JWKS kept from before ("No keys found"
/// leaves `UrlJwkProvider`'s cached list in place).
#[sqlx::test(migrations = false)]
async fn empty_refetch_keeps_the_previous_jwks(pool: PgPool) {
    let (base, fake) = setup(&pool).await;
    assert_eq!(
        bearer(&base, &sign(&claims("k@lunatech.nl"))).await.0,
        200,
        "loads the JWKS (rsa, ec, ...)"
    );
    *fake.answer.lock().await = Jwks::Keys(json!({"keys": []}));
    let ghost = sign_with(
        Algorithm::RS256,
        "rsa2048",
        Some("ghost"),
        &claims("k@lunatech.nl"),
    );
    assert_eq!(bearer(&base, &ghost).await.0, 401, "refetch finds no keys");
    let ec = sign_with(
        Algorithm::ES256,
        "ec256",
        Some("ec"),
        &claims("k@lunatech.nl"),
    );
    assert_eq!(
        bearer(&base, &ec).await.0,
        200,
        "a never-used key of the kept JWKS still works"
    );
}

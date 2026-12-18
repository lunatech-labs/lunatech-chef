//! U-00b2: the fake Keycloak on its own (the verifier proof is `chef/tests/keycloak_double.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use parity::client::{ClientConfig, HttpRequest, send};
use parity::doubles::clock::SharedClock;
use parity::doubles::keycloak::{CLIENT_ID, FakeKeycloak, ISSUER, KEY_ID, LIFETIME};
use parity::replay::Tokens;
use serde_json::{Value, json};

const NOON: i64 = 1_797_249_600; // 2026-12-14T12:00:00Z

async fn jwks(k: &FakeKeycloak) -> Value {
    let addr = k
        .jwks_url
        .strip_prefix("http://")
        .unwrap()
        .split('/')
        .next()
        .unwrap();
    let req = HttpRequest {
        method: "GET".into(),
        target: "/certs".into(),
        headers: vec![
            ("Host".into(), addr.into()),
            ("Connection".into(), "close".into()),
        ],
        body: None,
    };
    let r = send(addr, &req, &ClientConfig::default()).await.unwrap();
    assert_eq!(r.status, 200);
    serde_json::from_slice(&r.body).unwrap()
}

/// Verifies the signature against the served JWKS (the time claims are checked separately).
fn verify(token: &str, keys: &Value) -> Value {
    let key = &keys["keys"][0];
    let dk =
        DecodingKey::from_rsa_components(key["n"].as_str().unwrap(), key["e"].as_str().unwrap())
            .unwrap();
    let mut v = Validation::new(Algorithm::RS256);
    v.validate_exp = false;
    v.set_audience(&[CLIENT_ID]);
    v.set_issuer(&[ISSUER]);
    decode::<Value>(token, &dk, &v).unwrap().claims
}

#[tokio::test]
async fn a_token_per_golden_actor_signed_with_the_served_key() {
    let k = FakeKeycloak::start(SharedClock::new(NOON)).await.unwrap();
    let keys = jwks(&k).await;
    assert_eq!(keys["keys"][0]["kid"], KEY_ID);
    assert_eq!(keys["keys"][0]["kty"], "RSA");
    let admin = k.token("admin").unwrap().unwrap();
    let h = decode_header(&admin).unwrap();
    assert_eq!((h.alg, h.kid.as_deref()), (Algorithm::RS256, Some("rsa")));
    let c = verify(&admin, &keys);
    assert_eq!(c["email"], "admin.user@lunatech.nl");
    assert_eq!(c["email_verified"], true);
    assert_eq!(c["roles"], json!(["admin"]));
    let normal = verify(&k.token("normal").unwrap().unwrap(), &keys);
    assert_eq!(normal["email"], "normal.user@lunatech.nl");
    assert_eq!(normal["roles"], json!([]));
    let unverified = verify(&k.token("unverified").unwrap().unwrap(), &keys);
    assert_eq!(unverified["email"], "unverified.user@lunatech.nl");
    assert_eq!(
        unverified["email_verified"], false,
        "a JSON false, the verifier needs `true`"
    );
}

#[tokio::test]
async fn tokens_follow_the_shared_clock() {
    let clock = SharedClock::new(NOON);
    let k = FakeKeycloak::start(clock.clone()).await.unwrap();
    let keys = jwks(&k).await;
    let first = verify(&k.token("admin").unwrap().unwrap(), &keys);
    assert_eq!(
        (first["iat"].as_i64(), first["exp"].as_i64()),
        (Some(NOON), Some(NOON + LIFETIME))
    );
    clock.advance(86_400);
    let next = verify(&k.token("admin").unwrap().unwrap(), &keys);
    assert_eq!(next["iat"].as_i64(), Some(NOON + 86_400));
    assert_eq!(next["exp"].as_i64(), Some(NOON + 86_400 + LIFETIME));
}

#[tokio::test]
async fn an_unknown_actor_has_no_token_and_the_tokens_trait_answers_like_token() {
    let k = FakeKeycloak::start(SharedClock::new(NOON)).await.unwrap();
    assert_eq!(k.token("nobody").unwrap(), None);
    assert_eq!(Tokens::token(&k, "nobody").await, Ok(None));
    let via_trait = Tokens::token(&k, "admin").await.unwrap().unwrap();
    assert_eq!(
        via_trait,
        k.token("admin").unwrap().unwrap(),
        "same claims, same instant, same key"
    );
}

#[tokio::test]
async fn the_jwks_fetches_are_counted() {
    let k = FakeKeycloak::start(SharedClock::new(NOON)).await.unwrap();
    assert_eq!(k.fetches(), 0);
    jwks(&k).await;
    jwks(&k).await;
    assert_eq!(k.fetches(), 2);
}

#[tokio::test]
async fn claims_can_be_changed_and_signed_for_the_negative_cases() {
    let k = FakeKeycloak::start(SharedClock::new(NOON)).await.unwrap();
    let keys = jwks(&k).await;
    let mut claims = k.claims("normal").unwrap();
    claims["iss"] = json!("http://other.test/realms/x");
    let token = k.sign(&claims).unwrap();
    let key = &keys["keys"][0];
    let dk =
        DecodingKey::from_rsa_components(key["n"].as_str().unwrap(), key["e"].as_str().unwrap())
            .unwrap();
    let mut v = Validation::new(Algorithm::RS256);
    v.validate_exp = false;
    v.set_audience(&[CLIENT_ID]);
    v.set_issuer(&[ISSUER]);
    assert!(
        decode::<Value>(&token, &dk, &v).is_err(),
        "another issuer is refused"
    );
}

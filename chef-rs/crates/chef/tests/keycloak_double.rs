//! U-00b2: the fake Keycloak of the parity harness through U-00c's real verifier and the real app
//! (`app_with_routes` with the guarded test routes). The proof lives here and not in `parity`
//! because `chef` dev-depends on `parity`.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use std::sync::Arc;

use chef::domain::clock::Clock;
use chef::integrations::keycloak::KeycloakVerifier;
use chrono::{DateTime, Utc};
use common::*;
use parity::client::{ClientConfig, HttpRequest, send};
use parity::doubles::clock::SharedClock;
use parity::doubles::keycloak::{CLIENT_ID, FakeKeycloak, ISSUER, LIFETIME};
use parity::manifest::Manifest;
use parity::outcome::Outcome;
use parity::replay::{NoHooks, Replay, Selection};
use parity::scenario::Scenario;
use parity::{golden_dir, manifest_path};
use sqlx::PgPool;

/// The service's clock, following the harness's shared clock.
struct Following(SharedClock);

impl Clock for Following {
    fn now(&self) -> DateTime<Utc> {
        self.0.instant().unwrap()
    }
}

/// 2026-12-14, noon in Amsterdam.
fn day_one() -> SharedClock {
    SharedClock::at(chef::domain::clock::FixedClock::on(capture_day()).0)
}

async fn world(pool: PgPool, clock: &SharedClock) -> (String, FakeKeycloak) {
    apply_legacy_schema(&pool).await;
    let fake = FakeKeycloak::start(clock.clone()).await.unwrap();
    let mut s = state(&std::env::temp_dir());
    s.pool = pool;
    s.clock = Arc::new(Following(clock.clone()));
    s.verifier = Arc::new(KeycloakVerifier::new(&fake.jwks_url, ISSUER, CLIENT_ID));
    (spawn_with_routes(s, guarded_routes()).await, fake)
}

async fn get(addr: &str, path: &str, token: Option<&str>) -> (u16, String) {
    let mut headers = vec![
        ("Host".to_owned(), addr.to_owned()),
        ("Connection".to_owned(), "close".to_owned()),
    ];
    if let Some(t) = token {
        headers.push(("Authorization".into(), format!("Bearer {t}")));
    }
    let req = HttpRequest {
        method: "GET".into(),
        target: path.into(),
        headers,
        body: None,
    };
    let r = send(addr, &req, &ClientConfig::default()).await.unwrap();
    (r.status, String::from_utf8_lossy(&r.body).into_owned())
}

const UNAUTH: (u16, &str) = (401, "Token is not valid or has expired");

#[sqlx::test(migrations = false)]
async fn the_tokens_of_the_golden_actors_are_judged_as_the_legacy_judges_them(pool: PgPool) {
    let clock = day_one();
    let (addr, fake) = world(pool, &clock).await;
    let tok = |a: &str| fake.token(a).unwrap().unwrap();
    let (s, b) = get(&addr, "/t/admin", Some(&tok("admin"))).await;
    assert_eq!((s, b.as_str()), (200, "admin-ok"));
    let (s, _) = get(&addr, "/t/admin", Some(&tok("normal"))).await;
    assert_eq!(s, 403, "a verified user without the admin role");
    let (s, b) = get(&addr, "/t/admin", Some(&tok("unverified"))).await;
    assert_eq!((s, b.as_str()), UNAUTH, "email_verified false");
    let (s, b) = get(&addr, "/t/admin", None).await;
    assert_eq!((s, b.as_str()), UNAUTH);
    assert_eq!(fake.fetches(), 1, "one JWKS fetch for all of them");
}

#[sqlx::test(migrations = false)]
async fn an_expired_token_and_a_token_of_another_issuer_are_refused(pool: PgPool) {
    let clock = day_one();
    let (addr, fake) = world(pool, &clock).await;
    let old = fake.token("admin").unwrap().unwrap();
    assert_eq!(get(&addr, "/t/admin", Some(&old)).await.0, 200);
    clock.advance(LIFETIME + 1);
    let (s, b) = get(&addr, "/t/admin", Some(&old)).await;
    assert_eq!(
        (s, b.as_str()),
        UNAUTH,
        "exp has passed on the service's clock"
    );
    let fresh = fake.token("admin").unwrap().unwrap();
    assert_eq!(
        get(&addr, "/t/admin", Some(&fresh)).await.0,
        200,
        "minted at the new instant"
    );
    let mut claims = fake.claims("admin").unwrap();
    claims["iss"] = "http://other.test/realms/x".into();
    let foreign = fake.sign(&claims).unwrap();
    assert_eq!(get(&addr, "/t/admin", Some(&foreign)).await.0, 401);
    let mut claims = fake.claims("admin").unwrap();
    claims["aud"] = "another-client".into();
    assert_eq!(
        get(&addr, "/t/admin", Some(&fake.sign(&claims).unwrap()))
            .await
            .0,
        401
    );
}

#[sqlx::test(migrations = false)]
async fn after_the_clock_moves_a_day_new_tokens_work_and_the_old_ones_do_not(pool: PgPool) {
    let clock = day_one();
    let (addr, fake) = world(pool, &clock).await;
    let day_one_token = fake.token("admin").unwrap().unwrap();
    clock.advance(86_400); // steps 130-202 were captured on the next day
    assert_eq!(get(&addr, "/t/admin", Some(&day_one_token)).await.0, 401);
    let day_two = fake.token("admin").unwrap().unwrap();
    assert_eq!(get(&addr, "/t/admin", Some(&day_two)).await.0, 200);
}

#[sqlx::test(migrations = false)]
async fn the_loop_gets_its_tokens_from_the_fake_and_golden_step_6_matches(pool: PgPool) {
    let clock = day_one();
    let (addr, fake) = world(pool, &clock).await;
    let sc = Scenario::load(&golden_dir()).unwrap();
    let m = Manifest::load(&manifest_path()).unwrap();
    let replay = Replay::new(
        &sc,
        &m,
        addr,
        ClientConfig::default(),
        ["U-00a", "U-00c", "U-03"],
    );
    // step 6: GET /me with the unverified user's token: 401 and the text of the golden
    let r = replay
        .run(&Selection::Steps(vec![6]), &fake, &mut NoHooks)
        .await
        .unwrap();
    assert_eq!(r.steps[0].1, Outcome::Matched, "{}", r.summary());
    // step 7 is anonymous: the stub's 401 is the golden's
    let r = replay
        .run(&Selection::Steps(vec![7]), &fake, &mut NoHooks)
        .await
        .unwrap();
    assert!(r.passes(), "{}", r.summary());
}

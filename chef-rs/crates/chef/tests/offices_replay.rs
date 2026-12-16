//! U-01 (the pilot): the 45 golden steps of the offices unit, replayed through the real app
//! (`chef::app`) with the fake Keycloak, the schema fixture in a database of its own, and one
//! shared clock that follows the capture day of each step (2026-12-14 up to step 129, 2026-12-15
//! from step 130).

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use std::sync::Arc;

use chef::domain::clock::FixedClock;
use chef::integrations::keycloak::KeycloakVerifier;
use common::*;
use parity::client::ClientConfig;
use parity::doubles::clock::SharedClock;
use parity::doubles::keycloak::{CLIENT_ID, FakeKeycloak, ISSUER};
use parity::labels::Labels;
use parity::manifest::Manifest;
use parity::outcome::{Outcome, Report};
use parity::replay::{BoxFuture, Hooks, Replay, Selection};
use parity::scenario::Scenario;
use parity::{golden_dir, manifest_path};
use sqlx::PgPool;

/// Moves the shared clock to noon in Amsterdam on the capture day of the step about to run (the
/// loop has already set the labels' day from the manifest's ranges).
struct FollowsTheCaptureDay(SharedClock);

impl Hooks for FollowsTheCaptureDay {
    fn before<'a>(
        &'a mut self,
        _step: u32,
        labels: &'a mut Labels,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.0.set_instant(FixedClock::on(labels.today()).0);
            Ok(())
        })
    }
}

const BUILT: [&str; 6] = ["U-00a", "U-00c", "U-00d1", "U-00d2a", "U-00d2b", "U-01"];

/// The real app on a port of its own, over a fresh legacy schema.
async fn world(pool: PgPool, clock: &SharedClock) -> (String, FakeKeycloak) {
    apply_legacy_schema(&pool).await;
    let fake = FakeKeycloak::start(clock.clone()).await.unwrap();
    let mut s = state(&spa_root("offices-replay"));
    s.pool = pool;
    s.clock = Arc::new(Following(clock.clone()));
    s.verifier = Arc::new(KeycloakVerifier::new(&fake.jwks_url, ISSUER, CLIENT_ID));
    let base = spawn(s).await;
    (base.strip_prefix("http://").unwrap().to_owned(), fake)
}

async fn replay(pool: PgPool, selection: Selection) -> Report {
    let sc = Scenario::load(&golden_dir()).unwrap();
    let m = Manifest::load(&manifest_path()).unwrap();
    let clock = SharedClock::at(FixedClock::on(capture_day()).0);
    let (addr, fake) = world(pool, &clock).await;
    let mut hooks = FollowsTheCaptureDay(clock);
    Replay::new(&sc, &m, addr, ClientConfig::default(), BUILT)
        .run(&selection, &fake, &mut hooks)
        .await
        .unwrap()
}

fn outcome(r: &Report, n: u32) -> &Outcome {
    &r.steps.iter().find(|(s, _)| *s == n).unwrap().1
}

#[sqlx::test(migrations = false)]
async fn the_45_steps_of_the_offices_unit_match_the_golden(pool: PgPool) {
    let r = replay(pool, Selection::Unit("U-01".into())).await;
    assert_eq!(r.steps.len(), 45, "{}", r.summary());
    assert!(r.passes(), "{}", r.summary());
    let c = r.counts();
    assert_eq!((c.differs, c.failed, c.blocked, c.deferred), (0, 0, 0, 0));
    // the signed masks are used exactly where the manifest says
    for n in [15, 16, 197, 131, 177, 178] {
        assert!(
            matches!(
                outcome(&r, n),
                Outcome::MatchedMasked { .. } | Outcome::AcceptedDifference(_) | Outcome::Matched
            ),
            "step {n}"
        );
    }
    assert!(
        r.rules
            .iter()
            .any(|x| x.label == "office:Rotterdam" && x.result == "bound 1")
    );
    assert!(
        r.rules
            .iter()
            .any(|x| x.label == "office:Amsterdam" && x.result == "bound 1")
    );
}

#[sqlx::test(migrations = false)]
async fn the_offices_paths_of_u_00d1_are_no_longer_blocked(pool: PgPool) {
    // 174, 181, 190-192 and 194 are paths of the offices routes (owned by U-00d1) that needed an
    // admin token and an existing office; with U-01's steps before them they run
    let mut steps: Vec<u32> = Vec::new();
    let m = Manifest::load(&manifest_path()).unwrap();
    steps.extend(m.steps.iter().filter(|s| s.owner == "U-01").map(|s| s.step));
    steps.extend([174, 181, 190, 191, 192, 194]);
    let r = replay(pool, Selection::Steps(steps)).await;
    for n in [174, 181, 190, 191, 192, 194] {
        assert!(outcome(&r, n).passes(), "step {n}: {}", r.summary());
    }
    assert!(r.passes(), "{}", r.summary());
}

//! U-01 (the pilot): the 45 golden steps of the offices unit, replayed through the real app
//! (`chef::app`) with the fake Keycloak, the schema fixture in a database of its own, and one
//! shared clock that follows the capture day of each step (2026-12-14 up to step 129, 2026-12-15
//! from step 130).

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use chef::domain::clock::FixedClock;
use chrono::NaiveDate;
use common::*;
use parity::client::ClientConfig;
use parity::doubles::clock::SharedClock;
use parity::labels::Labels;
use parity::manifest::Manifest;
use parity::outcome::{Outcome, Report};
use parity::replay::{BoxFuture, Hooks, Replay, Selection};
use parity::scenario::Scenario;
use parity::{golden_dir, manifest_path};
use sqlx::PgPool;
use std::sync::{Arc, Mutex};

/// Moves the shared clock to noon in Amsterdam on the capture day of the step about to run (the
/// loop has already set the labels' day from the manifest's ranges).
struct FollowsTheCaptureDay(SharedClock, Arc<Mutex<Vec<(u32, NaiveDate)>>>);

impl Hooks for FollowsTheCaptureDay {
    fn before<'a>(
        &'a mut self,
        step: u32,
        labels: &'a mut Labels,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.0.set_instant(FixedClock::on(labels.today()).0);
            // the day the service clock reads, as the hook set it (Amsterdam noon)
            let seen = self.0.instant().map(|t| t.date_naive());
            if let (Ok(mut days), Some(d)) = (self.1.lock(), seen) {
                days.push((step, d));
            }
            Ok(())
        })
    }
}

const BUILT: [&str; 6] = ["U-00a", "U-00c", "U-00d1", "U-00d2a", "U-00d2b", "U-01"];

async fn replay(pool: PgPool, selection: Selection) -> (Report, Vec<(u32, NaiveDate)>) {
    let sc = Scenario::load(&golden_dir()).unwrap();
    let m = Manifest::load(&manifest_path()).unwrap();
    let clock = SharedClock::at(FixedClock::on(capture_day()).0);
    let (addr, fake) = real_app(pool, &clock, "offices-replay").await;
    let days = Arc::new(Mutex::new(Vec::new()));
    let mut hooks = FollowsTheCaptureDay(clock, days.clone());
    let report = Replay::new(&sc, &m, addr, ClientConfig::default(), BUILT)
        .run(&selection, &fake, &mut hooks)
        .await
        .unwrap();
    let days = days.lock().unwrap().clone();
    (report, days)
}

fn outcome(r: &Report, n: u32) -> &Outcome {
    &r.steps.iter().find(|(s, _)| *s == n).unwrap().1
}

#[sqlx::test(migrations = false)]
async fn the_45_steps_of_the_offices_unit_match_the_golden(pool: PgPool) {
    let (r, days) = replay(pool, Selection::Unit("U-01".into())).await;
    assert_eq!(r.steps.len(), 45, "{}", r.summary());
    assert!(r.passes(), "{}", r.summary());
    let c = r.counts();
    assert_eq!((c.differs, c.failed, c.blocked, c.deferred), (0, 0, 0, 0));
    // the signed masks do their work exactly where the capture's answers differ in wording
    for n in [15, 131, 132, 135, 137, 138, 139, 140, 167] {
        assert!(
            matches!(outcome(&r, n), Outcome::MatchedMasked { .. }),
            "step {n}: {:?}",
            outcome(&r, n)
        );
    }
    for n in [177, 178] {
        assert!(
            matches!(outcome(&r, n), Outcome::AcceptedDifference(_)),
            "step {n}"
        );
    }
    // the hook moved the shared clock a day at step 130 (offices carry no date: this proves the
    // wiring; what the service does with a moved clock is `tests/offices.rs`)
    let day = |n: u32| days.iter().find(|(s, _)| *s == n).map(|(_, d)| *d);
    assert_eq!(day(129), NaiveDate::from_ymd_opt(2026, 12, 14));
    assert_eq!(day(130), NaiveDate::from_ymd_opt(2026, 12, 15));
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
    let (r, _) = replay(pool, Selection::Steps(steps)).await;
    for n in [174, 181, 190, 191, 192, 194] {
        assert!(outcome(&r, n).passes(), "step {n}: {}", r.summary());
    }
    assert!(r.passes(), "{}", r.summary());
}

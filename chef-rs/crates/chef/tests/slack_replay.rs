//! U-09: the golden steps of the Slack callback (A-02, `POST /slack`: yes, no, an office with
//! underscores, a bad value, an unknown attendance, a bad signature, a stale timestamp, no payload;
//! steps 83-90) and step 91 (U-06's view that reads what they changed), replayed through the real
//! app. The harness signs each request at the instant the service reads from its own clock
//! (`Hooks::now`), with the capture's secret, which the test config carries.
//!
//! The callbacks update attendances that other units made, so their steps are replayed too, in
//! scenario order and judged (the same selection as `attendances_replay.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use common::*;
use parity::outcome::{Outcome, Report};
use parity::replay::Selection;
use sqlx::PgPool;

fn outcome(r: &Report, n: u32) -> &Outcome {
    &r.steps.iter().find(|(s, _)| *s == n).unwrap().1
}

fn owned_by(unit: &str) -> Vec<u32> {
    let m = parity::manifest::Manifest::load(&parity::manifest_path()).unwrap();
    m.steps
        .iter()
        .filter(|s| s.owner == unit)
        .map(|s| s.step)
        .collect()
}

fn prerequisites() -> Vec<u32> {
    let mut v: Vec<u32> = (2..=6).chain(12..=35).collect();
    v.extend([95, 97]);
    v.extend(106..=110);
    v.extend(owned_by("U-04").into_iter().filter(|n| *n <= 113));
    v.extend(owned_by("U-05"));
    v.extend(owned_by("U-06"));
    v
}

#[sqlx::test(migrations = false)]
async fn the_8_callbacks_and_the_step_that_reads_them_match_the_golden(pool: PgPool) {
    let own = owned_by("U-09");
    assert_eq!(own.len(), 8);
    let mut steps = prerequisites();
    steps.extend(&own);
    steps.sort_unstable();
    let (r, _) = replay_through_app(pool, Selection::Steps(steps.clone()), "slack-replay").await;
    assert_eq!(r.steps.len(), steps.len(), "{}", r.summary());
    for n in own.iter().chain(&[91]) {
        let o = outcome(&r, *n);
        assert!(
            matches!(o, Outcome::Matched | Outcome::MatchedMasked { .. }),
            "step {n}: {o:?}\n{}",
            r.summary()
        );
    }
    let c = r.counts();
    assert_eq!(
        (c.differs, c.failed, c.deferred, c.blocked),
        (0, 0, 0, 0),
        "{}",
        r.summary()
    );
}

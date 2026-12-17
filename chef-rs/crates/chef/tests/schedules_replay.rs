//! U-04: the golden steps of the lunches unit (`/schedules`, `/schedulesWithMenusInfo`,
//! `/recurrentschedules`, `/recurrentSchedulesWithMenusInfo`, and the date steps of DECODE),
//! replayed through the real app.
//!
//! The lunches carry offices, menus with their dishes and users in their answers. Seeding them by
//! hand would copy the golden's data into a test; instead the steps that make them in the capture
//! (U-03's first logins, U-01's offices, U-02's dishes and menus, all accepted and in `BUILT`) are
//! replayed first, in scenario order, and their own answers are judged too. Steps 101-104 and 113
//! `require` U-05 (the job of step 97 changed what they read): they stay `Blocked` here and are
//! proven by the full replay. So are steps 147, 148, 151, 155 and 156: the manifest does not say it,
//! but their answers list the lunches `from-R1` and `from-R4` that the job makes, so their labels
//! cannot be bound without it (`Blocked` on the label, reported to the lead); the same query shapes
//! are covered with seeded lunches in `schedules.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use common::*;
use parity::outcome::{Outcome, Report};
use parity::replay::Selection;
use sqlx::PgPool;

/// Steps of U-04 that `require` U-05 in the manifest.
const NEEDS_U05: [u32; 5] = [101, 102, 103, 104, 113];

/// Steps whose answers list the lunches the job of U-05 makes (the manifest has no `requires`).
const NEEDS_THE_JOB_LUNCHES: [u32; 5] = [147, 148, 151, 155, 156];

/// What the lunches need from other units, in scenario order: the users (2-6), the offices
/// (12-20), the dishes and menus (21-35) and the third menu (95).
fn prerequisites() -> Vec<u32> {
    let mut v: Vec<u32> = (2..=6).chain(12..=35).collect();
    v.push(95);
    v
}

fn outcome(r: &Report, n: u32) -> &Outcome {
    &r.steps.iter().find(|(s, _)| *s == n).unwrap().1
}

fn u04_steps() -> Vec<u32> {
    let m = parity::manifest::Manifest::load(&parity::manifest_path()).unwrap();
    m.steps
        .iter()
        .filter(|s| s.owner == "U-04")
        .map(|s| s.step)
        .collect()
}

#[sqlx::test(migrations = false)]
async fn the_26_runnable_steps_of_the_lunches_unit_match_the_golden(pool: PgPool) {
    let own = u04_steps();
    assert_eq!(own.len(), 36);
    let mut steps = prerequisites();
    steps.extend(&own);
    steps.sort_unstable();
    let (r, _) =
        replay_through_app(pool, Selection::Steps(steps.clone()), "schedules-replay").await;
    assert_eq!(r.steps.len(), steps.len(), "{}", r.summary());
    for n in &own {
        let o = outcome(&r, *n);
        if NEEDS_U05.contains(n) {
            assert_eq!(*o, Outcome::Blocked("needs U-05".into()), "step {n}");
        } else if NEEDS_THE_JOB_LUNCHES.contains(n) {
            let Outcome::Blocked(why) = o else {
                panic!("step {n}: {o:?}")
            };
            assert!(why.contains("schedule:from-R"), "step {n}: {why}");
        } else {
            assert!(
                matches!(o, Outcome::Matched | Outcome::MatchedMasked { .. }),
                "step {n}: {o:?}\n{}",
                r.summary()
            );
        }
    }
    // the steps of the other units that were replayed only to make the labels: all still match
    for n in prerequisites() {
        let o = outcome(&r, n);
        assert!(
            matches!(o, Outcome::Matched | Outcome::MatchedMasked { .. }),
            "prerequisite step {n}: {o:?}\n{}",
            r.summary()
        );
    }
    let c = r.counts();
    assert_eq!(
        (c.differs, c.failed, c.deferred),
        (0, 0, 0),
        "{}",
        r.summary()
    );
    assert_eq!(c.blocked, 10, "{}", r.summary());
    // the five lunches and the four recurrent rules of the scenario were learned from the answers
    for label in ["schedule:S1", "schedule:S5", "recurrent:R1", "recurrent:R4"] {
        assert!(
            r.rules.iter().any(|x| x.label == label),
            "{label}: {:?}",
            r.rules
        );
    }
}

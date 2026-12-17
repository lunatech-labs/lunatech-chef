//! The whole golden scenario, the 202 steps in order, through the real `chef::app` against a
//! fresh database: the proof of gate 3 ("100 percent pass on the golden datasets").
//!
//! One run, every unit built, every outside system replaced by the harness's double: the fake
//! Keycloak (tokens), the SMTP sink (the monthly mail, step 105), the signed Slack callbacks
//! (steps 83-90; the service's signing secret is the capture's, the harness signs at the
//! service's own clock). The jobs run through their own functions at the steps the capture
//! started them (the recurrent job before step 98, the monthly report at step 105): nothing waits
//! for a cron, and the Slack job is not part of the golden. Nothing leaves localhost.
//!
//! **Every step runs on 2026-12-15** (decided by the lead, 2026-12-17). The DECODE steps (130+)
//! were captured on that day "after replaying steps 001-129 on that day": what they list of the
//! lunches the recurrent job made (steps 147, 148, 151, 155, 156) is relative to it. The steps
//! before 130 were captured on 2026-12-14 and use relative dates (`D+n`) and labels, which match
//! on any day (the unit replays of U-04 and U-05 already ran them on 12-15).

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use chrono::NaiveDate;
use common::*;
use parity::outcome::Outcome;
use parity::replay::Selection;
use sqlx::PgPool;

#[sqlx::test(migrations = false)]
async fn the_202_steps_of_the_golden_scenario_all_pass(pool: PgPool) {
    let day = NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
    let (r, _) = replay_through_app_on(pool, Selection::All, "full-replay", &[], Some(day)).await;
    let c = r.counts();
    assert_eq!(r.steps.len(), 202, "{}", r.summary());
    let failing: Vec<_> = r
        .steps
        .iter()
        .filter(|(_, o)| !o.passes())
        .map(|(n, o)| format!("step {n}: {o:?}"))
        .collect();
    assert!(failing.is_empty(), "{failing:#?}\n{}", r.summary());
    // what the 202 are, so that a change in the mix is seen
    println!(
        "full replay: {} matched, {} masked, {} accepted differences, {} differs, {} failed, {} deferred, {} blocked",
        c.matched,
        c.matched_masked,
        c.accepted_difference,
        c.differs,
        c.failed,
        c.deferred,
        c.blocked
    );
    assert_eq!(
        (c.differs, c.failed, c.deferred, c.blocked),
        (0, 0, 0, 0),
        "{}",
        r.summary()
    );
    // the only accepted differences are the two of `parity.md` (non-ASCII parameter names, 177-178)
    let accepted: Vec<u32> = r
        .steps
        .iter()
        .filter(|(_, o)| matches!(o, Outcome::AcceptedDifference(_)))
        .map(|(n, _)| *n)
        .collect();
    assert!(
        accepted.iter().all(|n| [177, 178].contains(n)),
        "{accepted:?}"
    );
}

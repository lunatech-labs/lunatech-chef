//! U-07: the golden steps of the monthly report (`GET /reports`: A-18, the anonymous step of A-03
//! and the DECODE steps 160-164), replayed through the real app. The workbook answers are compared
//! as cell dumps (`parity.md`: sheet names and order, every non-empty cell and its position).
//!
//! The report reads what accepted units made, so their steps are replayed too, in scenario order
//! and judged: every step before 122 that is owned by a built unit. The Slack callbacks (83-90,
//! U-09), the report mail (105, U-08) and step 91 (U-06, `requires` U-09) are out of the selection
//! or blocked. The DECODE steps run on 2026-12-15, the day they were captured (`run_on`).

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

/// What the report reads: the steps of the built units before 122 (not the Slack callbacks, not
/// the report mail, not step 91).
fn prerequisites() -> Vec<u32> {
    let m = parity::manifest::Manifest::load(&parity::manifest_path()).unwrap();
    m.steps
        .iter()
        .filter(|s| s.step < 122 && !["U-07", "U-08", "U-09"].contains(&s.owner.as_str()))
        .filter(|s| s.step != 91)
        .map(|s| s.step)
        .collect()
}

#[sqlx::test(migrations = false)]
async fn the_13_steps_of_the_report_unit_match_the_golden(pool: PgPool) {
    let own = owned_by("U-07");
    assert_eq!(own.len(), 13);
    let mut steps = prerequisites();
    steps.extend(&own);
    steps.sort_unstable();
    let (r, _) = replay_through_app(pool, Selection::Steps(steps.clone()), "reports-replay").await;
    assert_eq!(r.steps.len(), steps.len(), "{}", r.summary());
    for n in &own {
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

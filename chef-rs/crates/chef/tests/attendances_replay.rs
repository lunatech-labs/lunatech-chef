//! U-06: the golden steps of the attendance and guest unit (`/attendances`,
//! `/attendancesWithScheduleInfo`, `/externalAttendances`, `/externalAttendancesWithScheduleInfo`,
//! `/schedulesWithAttendanceInfo`, and the anonymous `PUT` of step 11), replayed through the real
//! app.
//!
//! What the views read is made by accepted units, so their steps are replayed too, in scenario
//! order, and judged: users 2-6, offices 12-20, dishes and menus 21-35, menu C 95 and its delete
//! 97, the later deletes 106-110, the lunches and rules of U-04 up to step 113, and the job of
//! U-05 (steps 98-100, run by the hook's trigger). Step 91 `requires` U-09: the Slack callbacks of
//! steps 83-90 change the attendance it reads: while that unit was not built it stayed `Blocked`;
//! since U-09 the callbacks (steps 83-90) are replayed with it and it matches.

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

/// What the views read, made by accepted units.
fn prerequisites() -> Vec<u32> {
    let mut v: Vec<u32> = (2..=6).chain(12..=35).collect();
    v.extend([95, 97]);
    v.extend(106..=110);
    v.extend(owned_by("U-04").into_iter().filter(|n| *n <= 113));
    v.extend(owned_by("U-05"));
    v
}

#[sqlx::test(migrations = false)]
async fn the_25_steps_of_the_attendance_unit_match_the_golden(pool: PgPool) {
    let own = owned_by("U-06");
    assert_eq!(own.len(), 25);
    let mut steps = prerequisites();
    steps.extend(owned_by("U-09")); // the Slack callbacks that step 91 reads
    steps.extend(&own);
    steps.sort_unstable();
    let (r, _) =
        replay_through_app(pool, Selection::Steps(steps.clone()), "attendances-replay").await;
    assert_eq!(r.steps.len(), steps.len(), "{}", r.summary());
    for n in &steps {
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
    // the attendances and guest rows of the scenario were learned from the views
    for prefix in ["attendance:normal:", "attendance:admin:", "external:"] {
        assert!(
            r.rules.iter().any(|x| x.label.starts_with(prefix)),
            "{prefix}: {:?}",
            r.rules
        );
    }
}

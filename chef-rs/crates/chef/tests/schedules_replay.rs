//! U-04 and U-05: the golden steps of the lunches (`/schedules`, `/schedulesWithMenusInfo`,
//! `/recurrentschedules`, `/recurrentSchedulesWithMenusInfo`, the date steps of DECODE) and of the
//! recurrent job (B-01, steps 98-100), replayed through the real app in one scenario.
//!
//! The lunches carry offices, menus with their dishes and users in their answers, and the job's
//! effect shows in the steps after it. Seeding them by hand would copy the golden's data into a
//! test; instead the steps that make that state in the capture (U-03's first logins, U-01's
//! offices, U-02's dishes and menus, their later deletes, all accepted and in `BUILT`) are
//! replayed too, in scenario order, and their own answers are judged. The job is run by the
//! hook's `trigger("recurrent-schedules")` before step 98, at the capture day, through its own
//! function (`chef::jobs::recurrent_schedules::run`): nothing waits for a cron.
//!
//! **Every step runs on 2026-12-15**, the day of the DECODE capture ("steps 130-164 were captured
//! after replaying steps 001-129 on that day"): steps 147, 148, 151, 155 and 156 list lunches the
//! job made, so their `D+n` are relative to that day. The earlier steps are relative too, so they
//! match on any day. (The harness's `All` run, which moves the clock from 12-14 to 12-15 at step
//! 130, would see those five a day off: to settle at the gate.)

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use common::*;
use parity::outcome::{Outcome, Report};
use parity::replay::Selection;
use sqlx::PgPool;

/// What the lunches and the job read, made by accepted units, in scenario order: the users
/// (2-6), the offices (12-20), the dishes and menus (21-35), menu C and its delete (95, 97, the
/// job's D-1-19 case) and the later menu and office deletes with their cascades (106-110).
fn prerequisites() -> Vec<u32> {
    let mut v: Vec<u32> = (2..=6).chain(12..=35).collect();
    v.extend([95, 97]);
    v.extend(106..=110);
    v
}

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

#[sqlx::test(migrations = false)]
async fn the_39_steps_of_the_lunches_and_the_job_match_the_golden(pool: PgPool) {
    let (u4, u5) = (owned_by("U-04"), owned_by("U-05"));
    assert_eq!((u4.len(), u5.len()), (36, 3));
    let mut steps = prerequisites();
    steps.extend(&u4);
    steps.extend(&u5);
    steps.sort_unstable();
    // every step on the day of the DECODE capture, as that capture did (steps 147-156 read dates
    // of lunches the job made, relative to that day)
    let decode_day = chrono::NaiveDate::from_ymd_opt(2026, 12, 15).unwrap();
    let (r, _) = replay_through_app_on(
        pool,
        Selection::Steps(steps.clone()),
        "schedules-replay",
        &[],
        Some(decode_day),
    )
    .await;
    assert_eq!(r.steps.len(), steps.len(), "{}", r.summary());
    for n in u4.iter().chain(&u5).chain(&prerequisites()) {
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
    // the five lunches and the four recurrent rules of the scenario, and the two lunches the job
    // made, were learned from the answers
    for label in [
        "schedule:S1",
        "schedule:S5",
        "schedule:from-R1",
        "schedule:from-R4",
        "recurrent:R1",
        "recurrent:R4",
    ] {
        assert!(
            r.rules.iter().any(|x| x.label == label),
            "{label}: {:?}",
            r.rules
        );
    }
}

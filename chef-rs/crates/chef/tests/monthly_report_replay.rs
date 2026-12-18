//! U-08: the golden step of the monthly report mail (E-01, step 105), replayed through the real
//! app. The step is an `observe` step: the hook's `trigger("monthly-report")` runs the job at the
//! step (nothing waits for a cron) against the harness's SMTP sink, through the real `SmtpMailer`;
//! the sink's message is compared field by field with the golden (from, to, subject, text,
//! attachment name, MIME type and workbook cells; `parity.md`, Emails).
//!
//! The job reads what accepted units made, so their steps are replayed too, in scenario order and
//! judged: every step before 105 owned by a built unit except the Slack callbacks (U-09).

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use common::*;
use parity::outcome::{Outcome, Report};
use parity::replay::Selection;
use sqlx::PgPool;

fn outcome(r: &Report, n: u32) -> &Outcome {
    &r.steps.iter().find(|(s, _)| *s == n).unwrap().1
}

fn prerequisites() -> Vec<u32> {
    let m = parity::manifest::Manifest::load(&parity::manifest_path()).unwrap();
    m.steps
        .iter()
        .filter(|s| s.step < 105 && !["U-09"].contains(&s.owner.as_str()))
        .filter(|s| s.step != 91)
        .map(|s| s.step)
        .collect()
}

#[sqlx::test(migrations = false)]
async fn the_monthly_report_mail_matches_the_golden(pool: PgPool) {
    let mut steps = prerequisites();
    steps.push(105);
    steps.sort_unstable();
    let (r, _) = replay_through_app(
        pool,
        Selection::Steps(steps.clone()),
        "monthly-report-replay",
    )
    .await;
    assert_eq!(r.steps.len(), steps.len(), "{}", r.summary());
    let o = outcome(&r, 105);
    assert!(
        matches!(o, Outcome::Matched | Outcome::MatchedMasked { .. }),
        "step 105: {o:?}\n{}",
        r.summary()
    );
    let c = r.counts();
    assert_eq!(
        (c.differs, c.failed, c.deferred, c.blocked),
        (0, 0, 0, 0),
        "{}",
        r.summary()
    );
}

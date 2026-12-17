//! The cron of the jobs: a Quartz expression in Europe/Amsterdam and the loop that fires it
//! (ADR-002 amendment 2). The legacy's `cronSchedule(expr)` (`RCSchedulerTrigger.kt:32-36`; the
//! two other triggers are built the same way) builds a Quartz `CronExpression` in the JVM zone. Checked against the
//! legacy's own Quartz in `tests/cron.rs` (`jvm-oracle-cron.json`).
//!
//! The loop looks at the clock **once a second** and fires when a fire time has passed since the
//! last look: no sleep is ever computed across a change of summer time, a fake clock can drive
//! it, and a fire time missed while the service was down is not fired afterwards (Quartz's
//! in-memory store does not either).

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, LocalResult, TimeDelta, TimeZone, Utc};
use chrono_tz::Europe::Amsterdam;
use croner::Cron;
use croner::parser::{CronParser, Seconds};
use tracing::warn;

use crate::domain::clock::Clock;

/// A parsed Quartz expression.
#[derive(Debug, Clone)]
pub struct QuartzCron {
    cron: Cron,
}

impl QuartzCron {
    /// `new CronExpression(expr)`: a Quartz parse error (the legacy stops at start with it). Quartz
    /// asks for exactly one of day-of-month and day-of-week to be `?` ("Support for specifying
    /// both a day-of-week AND a day-of-month parameter is not implemented"), allows `?` nowhere
    /// else, and wants six or seven fields; the rest is `croner`'s parser with seconds required
    /// and weekdays numbered 1 = SUN. A few exotic forms Quartz accepts are **refused** here (the
    /// service then refuses to start, loudly): `L-n`, ranges of `W`, day names longer than three
    /// letters and weekday ranges that wrap (`FRI-MON`, `MON-SUN`); see `tests/cron.rs`.
    pub fn parse(expr: &str) -> Result<QuartzCron, String> {
        let fields: Vec<&str> = expr.split_whitespace().collect();
        if !(6..=7).contains(&fields.len()) {
            return Err(format!("{expr:?}: Quartz wants six or seven fields"));
        }
        let question = |i: usize| fields[i] == "?";
        if fields
            .iter()
            .enumerate()
            .any(|(i, f)| f.contains('?') && !(i == 3 || i == 5))
        {
            return Err(format!(
                "{expr:?}: '?' can only be specified for day-of-month or day-of-week"
            ));
        }
        if question(3) == question(5) {
            return Err(format!(
                "{expr:?}: exactly one of day-of-month and day-of-week must be '?'"
            ));
        }
        if expr.contains(['@', '+']) {
            return Err(format!("{expr:?}: not a Quartz expression"));
        }
        // a bare `L` in the weekday field is Saturday in Quartz (7); `croner` parses it and never fires
        let normalised: String = fields
            .iter()
            .enumerate()
            .map(|(i, f)| if i == 5 && *f == "L" { "7" } else { f })
            .collect::<Vec<_>>()
            .join(" ");
        let cron = CronParser::builder()
            .seconds(Seconds::Required)
            .alternative_weekdays(true)
            .sloppy_ranges(true)
            .build()
            .parse(&normalised)
            .map_err(|e| format!("{expr:?}: {e}"))?;
        Ok(QuartzCron { cron })
    }

    /// The first fire time strictly after `after` (`getNextValidTimeAfter`), `None` when there is
    /// none. Quartz works on the **wall clock** of the zone: the next fire time is looked for in
    /// local time, and a local time that does not exist (the hour clocks skip in spring) is
    /// **skipped**, one that exists twice (the hour clocks repeat in autumn) fires at the **later**
    /// of its two instants. `croner` does neither (it moves a gap time forward and takes the earlier
    /// instant), so it is asked for local times as if they were UTC, which has no summer time, and
    /// the instants are made here. Checked against Quartz itself in `tests/cron.rs`.
    pub fn next_after(&self, after: DateTime<Utc>) -> Option<DateTime<Utc>> {
        // an instant too close to chrono's last one cannot be put in a zone: there is no next time
        after.naive_utc().checked_add_signed(TimeDelta::days(2))?;
        let mut local = Utc.from_utc_datetime(&after.with_timezone(&Amsterdam).naive_local());
        loop {
            local = self.cron.find_next_occurrence(&local, false).ok()?;
            match Amsterdam.from_local_datetime(&local.naive_utc()) {
                LocalResult::Single(t) => return Some(t.with_timezone(&Utc)),
                LocalResult::Ambiguous(_, later) => return Some(later.with_timezone(&Utc)),
                LocalResult::None => {}
            }
        }
    }
}

/// What the loop remembers between two looks at the clock: the next fire time.
#[derive(Debug, Clone)]
pub struct Ticker {
    cron: QuartzCron,
    next: Option<DateTime<Utc>>,
}

impl Ticker {
    /// Starts at `now`: the first fire time is the first one after it (Quartz's in-memory store
    /// knows nothing of the time before the start).
    pub fn new(cron: QuartzCron, now: DateTime<Utc>) -> Ticker {
        let next = cron.next_after(now);
        if next.is_none() {
            warn!("The cron expression has no fire time after the start: the job never runs");
        }
        Ticker { cron, next }
    }

    /// One look at the clock: true when the stored fire time has come. Several fire times lost
    /// to a long stall fire **once** (Quartz's smart misfire policy for a cron trigger), and a
    /// clock that went back fires nothing and repeats nothing.
    pub fn tick(&mut self, now: DateTime<Utc>) -> bool {
        match self.next {
            Some(next) if now >= next => {
                self.next = self.cron.next_after(now);
                if self.next.is_none() {
                    warn!("The cron expression has no fire time left: the job does not run again");
                }
                true
            }
            _ => false,
        }
    }
}

/// Fires `job` at every fire time of `cron`, for ever. The job runs on its own task: a long run
/// does not delay the next look (Quartz does not forbid two runs of `RSJob` at once either).
pub async fn run_forever<F, Fut>(cron: QuartzCron, clock: Arc<dyn Clock>, job: F)
where
    F: Fn() -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    let mut ticker = Ticker::new(cron, clock.now());
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if ticker.tick(clock.now()) {
            tokio::spawn(job());
        }
    }
}

/// The way every job of the service is started (`Application.kt:146-168`): scheduled **only when
/// enabled**, with its cron. An expression Quartz would refuse is an error (the service does not
/// start); disabled is `Ok(None)`. The returned task is the loop: it ends with the runtime, or
/// when aborted. U-05, U-08 and U-09 use it.
pub fn spawn_scheduled<F, Fut>(
    enabled: bool,
    cron: &str,
    clock: Arc<dyn Clock>,
    job: F,
) -> Result<Option<tokio::task::JoinHandle<()>>, String>
where
    F: Fn() -> Fut + Send + 'static,
    Fut: Future<Output = ()> + Send + 'static,
{
    if !enabled {
        return Ok(None);
    }
    let cron = QuartzCron::parse(cron)?;
    Ok(Some(tokio::spawn(run_forever(cron, clock, job))))
}

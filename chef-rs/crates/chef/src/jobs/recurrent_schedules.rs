//! `RSJob.execute` (`schedulers/recurrentschedules/RSJob.kt:27-69`): the weekly job that turns the
//! recurrent rules due in the coming week into lunches.
//!
//! Window (D-1-09): rules whose next date is **strictly after today** and at most today + 7.
//! Nothing checks the rule's office or menu (D-1-19). Nothing is a transaction (D-1-13): for each
//! rule the lunch, the enrolment, the guest row and the rule's update are four separate writes,
//! and an error leaves the job at once, the earlier rules done and the later ones not. Only a
//! lunch whose insert wrote no row is skipped (logged, the rule not moved) and the loop goes on.
//! "Today" is an argument: the caller holds the clock.

use std::sync::Arc;

use chrono::{Days, NaiveDate};
use tokio::task::JoinHandle;
use tracing::{error, info};
use uuid::Uuid;

use super::cron::{QuartzCron, run_forever};
use crate::domain::clock::Clock;
use crate::domain::requests::{NewSchedule, UpdatedRecurrentSchedule};
use crate::store::{
    Pool, StoreError, attendances, external_attendances, recurrent_schedules, schedules,
};

/// One run; the number of lunches made (what the legacy's log reports as found is the number of
/// rules in the window). An error is what the JVM's uncaught exception is: the run is over.
pub async fn run(pool: &Pool, today: NaiveDate) -> Result<usize, StoreError> {
    info!("Starting job that updates recurrent schedules.");
    let in_a_week = today
        .checked_add_days(Days::new(7))
        .ok_or_else(|| StoreError("today + 7 days is out of range".into()))?;
    let rules = recurrent_schedules::get_interval_date(pool, today, in_a_week).await?;
    info!("Found {} recurrent schedules to be created.", rules.len());
    let mut made = 0;
    for rule in rules {
        let new = NewSchedule {
            menu_uuid: rule.menu_uuid,
            date: rule.next_date.into(),
            office_uuid: rule.office_uuid,
        };
        let lunch = Uuid::new_v4();
        if schedules::insert(pool, lunch, &new).await? == 1 {
            attendances::insert_attendance_all_users(pool, lunch, None).await?;
            external_attendances::insert(pool, lunch).await?;
            // `rec.nextDate.plusDays(rec.repetitionDays.toLong())`: a date past `LocalDate`'s
            // range is a `DateTimeException`; chrono's is narrower, an exception too
            let next = shifted(rule.next_date, rule.repetition_days)?;
            let moved = UpdatedRecurrentSchedule {
                menu_uuid: rule.menu_uuid,
                office_uuid: rule.office_uuid,
                repetition_days: rule.repetition_days,
                next_date: next.into(),
            };
            recurrent_schedules::update(pool, rule.uuid, &moved).await?;
            made += 1;
        } else {
            error!("Failed to create recurrent schedule for {rule:?}");
        }
    }
    Ok(made)
}

/// `date.plusDays(days)` with a negative interval going backwards.
fn shifted(date: NaiveDate, days: i32) -> Result<NaiveDate, StoreError> {
    let moved = if days >= 0 {
        date.checked_add_days(Days::new(u64::from(days.unsigned_abs())))
    } else {
        date.checked_sub_days(Days::new(u64::from(days.unsigned_abs())))
    };
    moved.ok_or_else(|| StoreError("the next date is out of range".into()))
}

/// `Application.kt:146-156`: the job is scheduled **only when enabled** (`RECURRENT_SCHEDULES_ENABLED`,
/// off by default), with `RECURRENT_SCHEDULES_CRON`. An expression Quartz would refuse is an error
/// (the service does not start); disabled is `Ok(None)`. The returned task is the loop: it
/// ends with the runtime, or when aborted.
pub fn start(
    enabled: bool,
    cron: &str,
    pool: Pool,
    clock: Arc<dyn Clock>,
) -> Result<Option<JoinHandle<()>>, String> {
    if !enabled {
        return Ok(None);
    }
    let cron = QuartzCron::parse(cron)?;
    let loop_clock = clock.clone();
    Ok(Some(tokio::spawn(run_forever(
        cron,
        loop_clock,
        move || {
            let (pool, clock) = (pool.clone(), clock.clone());
            async move {
                if let Err(e) = run(&pool, clock.today()).await {
                    error!("The recurrent schedules job failed: {e}");
                }
            }
        },
    ))))
}

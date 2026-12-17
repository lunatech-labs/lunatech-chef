//! `MRJob.execute` (`schedulers/monthlyreports/MRJob.kt:28-73`): on the first of the month, the
//! report of the **previous** month is built (U-07's query and workbook) and mailed
//! (`domain::mail`). Nothing is retried and nothing is partly sent: any failure (database,
//! workbook, an address the mailer refuses, the SMTP session) ends the run, and the legacy's job
//! only logs it. "Today" is an argument: the caller holds the clock.

use std::sync::Arc;

use chrono::NaiveDate;
use tokio::task::JoinHandle;
use tracing::{error, info};

use super::cron::spawn_scheduled;
use crate::domain::clock::Clock;
use crate::domain::mail::{MailSettings, Mailer, monthly_report_mail};
use crate::domain::report::{WorkbookWriter, build_workbook, month_window, previous_month};
use crate::store::{Pool, reports};

/// One run. The error is the exception's message: the caller logs it.
pub async fn run(
    pool: &Pool,
    today: NaiveDate,
    mailer: &dyn Mailer,
    writer: &dyn WorkbookWriter,
    settings: &MailSettings,
) -> Result<(), String> {
    info!("Starting job that creates and sends a monthly report");
    let (year, month, month_name) =
        previous_month(today).ok_or("the previous month is out of range")?;
    info!("building report for year {year}");
    info!("building report for month {month} {month_name}");
    let window =
        month_window(year, i32::try_from(month).map_err(|e| e.to_string())?).map_err(|e| e.0)?;
    let entries = match window {
        Some((first, last)) => reports::get_list_attendees_by_month(pool, first, last)
            .await
            .map_err(|e| e.0)?,
        None => Vec::new(),
    };
    let workbook = writer.write(&build_workbook(&entries)).map_err(|e| e.0)?;
    let mail = monthly_report_mail(settings, month_name, workbook).map_err(|e| e.0)?;
    mailer.send(&mail).await.map_err(|e| e.0)?;
    info!(
        "Monthly report for the month of {month_name} sent to {}",
        settings.to
    );
    Ok(())
}

/// `Application.kt:156-165`: scheduled only when `MONTHLY_REPORTS_ENABLED` (off by default), with
/// `MONTHLY_REPORTS_CRON` (`0 0 2 1 * ?`); see [`spawn_scheduled`].
pub fn start(
    enabled: bool,
    cron: &str,
    pool: Pool,
    clock: Arc<dyn Clock>,
    mailer: Arc<dyn Mailer>,
    writer: Arc<dyn WorkbookWriter>,
    settings: MailSettings,
) -> Result<Option<JoinHandle<()>>, String> {
    let job_clock = clock.clone();
    spawn_scheduled(enabled, cron, clock, move || {
        let (pool, clock) = (pool.clone(), job_clock.clone());
        let (mailer, writer, settings) = (mailer.clone(), writer.clone(), settings.clone());
        async move {
            if let Err(e) = run(&pool, clock.today(), &*mailer, &*writer, &settings).await {
                error!("The monthly report job failed: {e}");
            }
        }
    })
}

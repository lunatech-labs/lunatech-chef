//! `SBJob.execute` and `LunchReminderService.sendReminders`
//! (`schedulers/slackbot/SBJob.kt:16-22`, `slackbot/LunchReminderService.kt:29-83`): the lunch
//! reminder messages, and the sync of "inactive" with Slack.
//!
//! The run, as the legacy's: the unanswered attendances from today to four days on; none: end
//! (**D-1-16**: the sync does not run then); else `users.list` (**one page, D-1-15**), the active
//! members by lower-cased email, the **sync** of the users' inactive flag, then per email (the
//! first row's order): no member, no conversation or a failed post is logged and the run goes on, an
//! **exception for one user is logged and the next user goes on**; an exception of `users.list` or
//! of the sync's database writes ends the run. "Today" is an argument: the caller holds the clock.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::{Days, NaiveDate};
use tokio::task::JoinHandle;
use tracing::{error, info, warn};

use super::cron::spawn_scheduled;
use crate::domain::clock::Clock;
use crate::domain::slack::{AttendanceForSlackbot, SALUTATION, SlackApi, attachments_json};
use crate::store::{Pool, attendances_for_slackbot, users};

/// `DAYS_SPAN`: on Monday it covers Monday to Friday.
const DAYS_SPAN: u64 = 4;

/// One run. The error is the exception's message: the caller logs it.
pub async fn run(pool: &Pool, today: NaiveDate, slack: &dyn SlackApi) -> Result<(), String> {
    info!("Starting job that sends lunch reminders via Slack.");
    let until = today
        .checked_add_days(Days::new(DAYS_SPAN))
        .ok_or("the end of the reminder window is out of range")?;
    let missing = attendances_for_slackbot::get_missing_attendances(pool, today, until)
        .await
        .map_err(|e| e.0)?;
    if missing.is_empty() {
        info!("Lunchbot will not send any message. No attendances to be answered were found.");
        return Ok(());
    }
    info!("Lunchbot should send a total of {} messages", missing.len());

    // `groupBy { it.emailAddress }`: on the email as stored, in order of first appearance
    let mut by_email: Vec<(&str, Vec<&AttendanceForSlackbot>)> = Vec::new();
    for attendance in &missing {
        match by_email
            .iter_mut()
            .find(|(email, _)| *email == attendance.email_address)
        {
            Some((_, group)) => group.push(attendance),
            None => by_email.push((&attendance.email_address, vec![attendance])),
        }
    }
    let slack_users = slack.users_list().await.map_err(|e| e.0)?;
    if slack_users.is_empty() {
        error!("Slack users.list returned no users, aborting reminder run");
        return Ok(());
    }
    // email casing differs between chef and Slack profiles for some users; a later member wins
    let slack_id_by_email: HashMap<String, &str> = slack_users
        .iter()
        .filter(|u| !u.deleted)
        .filter_map(|u| u.email.as_ref().map(|e| (e.to_lowercase(), u.id.as_str())))
        .collect();

    sync_user_activity(pool, &slack_id_by_email.keys().cloned().collect()).await?;

    for (email, attendances) in by_email {
        let Some(slack_id) = slack_id_by_email.get(&email.to_lowercase()) else {
            warn!("No Slack match for {email}, skipping");
            continue;
        };
        if let Err(e) = remind(slack, email, slack_id, &attendances).await {
            error!(
                "Error sending lunch reminders to {email}, continuing with remaining users: {e}"
            );
        }
    }
    Ok(())
}

/// The `try` of one user: one conversation, then one message per attendance.
async fn remind(
    slack: &dyn SlackApi,
    email: &str,
    slack_id: &str,
    attendances: &[&AttendanceForSlackbot],
) -> Result<(), String> {
    let Some(channel) = slack.open_conversation(slack_id).await.map_err(|e| e.0)? else {
        error!("Could not open a Slack conversation for {email}");
        return Ok(());
    };
    for a in attendances {
        let attachments = attachments_json(a.attendance_uuid, a.date, &a.office, &a.menu_name);
        let sent = slack
            .post_message(&channel, SALUTATION, &attachments)
            .await
            .map_err(|e| e.0)?;
        if !sent {
            error!(
                "Slack chat.postMessage failed for {email}, continuing with remaining attendances"
            );
        }
    }
    Ok(())
}

/// `syncUserActivity`: Slack is the source of truth for "inactive". An empty set is a failing
/// token or scope, not an empty workspace: nothing changes.
async fn sync_user_activity(pool: &Pool, active: &HashSet<String>) -> Result<(), String> {
    if active.is_empty() {
        error!("Slack returned no active users with an email, skipping the user activity sync");
        return Ok(());
    }
    for user in users::get_all(pool).await.map_err(|e| e.0)? {
        let should_be_inactive = !active.contains(&user.email_address.to_lowercase());
        if user.is_inactive != should_be_inactive {
            users::update_inactive(pool, user.uuid, should_be_inactive)
                .await
                .map_err(|e| e.0)?;
            let change = if should_be_inactive {
                "inactive: no active Slack account"
            } else {
                "active: found in Slack again"
            };
            info!("Slack sync marked {} {change}", user.email_address);
        }
    }
    Ok(())
}

/// `Application.kt:166-168`: scheduled only when `SLACKBOT_ENABLED` (off by default), with
/// `SLACKBOT_CRON` (`0 0 10 ? * MON,TUE`) in Europe/Amsterdam; see [`spawn_scheduled`].
pub fn start(
    enabled: bool,
    cron: &str,
    pool: Pool,
    clock: Arc<dyn Clock>,
    slack: Arc<dyn SlackApi>,
) -> Result<Option<JoinHandle<()>>, String> {
    let job_clock = clock.clone();
    spawn_scheduled(enabled, cron, clock, move || {
        let (pool, clock, slack) = (pool.clone(), job_clock.clone(), slack.clone());
        async move {
            if let Err(e) = run(&pool, clock.today(), &*slack).await {
                error!("The Slack reminders job failed: {e}");
            }
        }
    })
}

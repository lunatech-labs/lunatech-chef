//! The Slack texts and the port (E-02, E-03, I-02). Pure: the HTTP call is `integrations::slack`'s.
//!
//! Legacy: `slackbot/SlackMessages.kt` (every text and the attachment JSON, "ported verbatim from
//! lunatech-slackbots lunch-bot"), `slackbot/SlackApi.kt` (the port), `domain/Attendance.kt:40-46`.
//! `tests/fixtures/jvm/oracle-slack.jsh` runs the legacy's `SlackMessages` for every text below.

use chrono::{Datelike, NaiveDate, Weekday};
use serde::Serialize;
use uuid::Uuid;

use super::BoxFuture;

/// `SlackMessages.ACTION_NAME`: the name of both buttons.
pub const ACTION_NAME: &str = "decision";

/// `SlackMessages.SALUTATION` (`SlackMessages.kt:15-16`).
pub const SALUTATION: &str = "Hello, LunchBot here. :robot_face:\nI would love to see you at the office. Are you joining us for lunch?";

/// `AttendanceForSlackbot`: one unanswered attendance, with what the message says about its lunch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttendanceForSlackbot {
    pub attendance_uuid: Uuid,
    pub email_address: String,
    pub date: NaiveDate,
    pub office: String,
    pub menu_name: String,
}

/// `SlackUser`: a member of the workspace, as `users.list` gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlackUser {
    pub id: String,
    pub deleted: bool,
    pub email: Option<String>,
}

/// A failed call to Slack: the message is what the job logs (the legacy's exception message).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlackError(pub String);

impl std::fmt::Display for SlackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// `SlackApi.kt`: the three calls of the reminder job. An `ok: false` answer is **not** an error
/// (the legacy logs it and answers empty, null or false); an exception is.
pub trait SlackApi: Send + Sync {
    /// `users.list`: one page only (D-1-15).
    fn users_list(&self) -> BoxFuture<'_, Result<Vec<SlackUser>, SlackError>>;
    /// `conversations.open`: the id of the direct channel with the user, or `None`.
    fn open_conversation<'a>(
        &'a self,
        user_id: &'a str,
    ) -> BoxFuture<'a, Result<Option<String>, SlackError>>;
    /// `chat.postMessage`: whether Slack said `ok`.
    fn post_message<'a>(
        &'a self,
        channel: &'a str,
        text: &'a str,
        attachments_json: &'a str,
    ) -> BoxFuture<'a, Result<bool, SlackError>>;
}

/// `SlackMessages.dayOfWeek` (`TextStyle.FULL_STANDALONE`, `Locale.ENGLISH`).
pub fn day_of_week(date: NaiveDate) -> &'static str {
    match date.weekday() {
        Weekday::Mon => "Monday",
        Weekday::Tue => "Tuesday",
        Weekday::Wed => "Wednesday",
        Weekday::Thu => "Thursday",
        Weekday::Fri => "Friday",
        Weekday::Sat => "Saturday",
        Weekday::Sun => "Sunday",
    }
}

#[derive(Serialize)]
struct Button {
    name: &'static str,
    text: String,
    #[serde(rename = "type")]
    kind: &'static str,
    style: &'static str,
    value: String,
}

#[derive(Serialize)]
struct Attachment {
    mrkdwn_in: [&'static str; 1],
    text: String,
    callback_id: String,
    actions: [Button; 2],
}

/// `SlackMessages.attachmentsJson` (`SlackMessages.kt:22-53`): a list of one attachment, in the
/// legacy's key order, written the way Jackson writes it.
pub fn attachments_json(
    attendance_uuid: Uuid,
    date: NaiveDate,
    office: &str,
    menu_name: &str,
) -> String {
    let day = day_of_week(date);
    let attachment = Attachment {
        mrkdwn_in: ["text"],
        text: format!("*Day*: {day}\n*Where*: {office}\n*Menu*: {menu_name}"),
        callback_id: format!("{office}_{day}"),
        actions: [
            Button {
                name: ACTION_NAME,
                text: format!("Yes, I'll be in {office}!"),
                kind: "button",
                style: "primary",
                value: format!("{attendance_uuid}_true"),
            },
            Button {
                name: ACTION_NAME,
                text: "Nope. :no_good:".to_owned(),
                kind: "button",
                style: "danger",
                value: format!("{attendance_uuid}_false"),
            },
        ],
    };
    // a struct of strings cannot fail to serialise
    jackson_hex(&serde_json::to_string(&[attachment]).unwrap_or_else(|_| "[]".into()))
}

/// Jackson writes the escape of a control character with **upper-case** hex (`\u001F`), serde_json
/// with lower-case: the `\uXXXX` escapes are rewritten (a `\\` before a `u` is a backslash of the
/// text and stays).
fn jackson_hex(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    let mut chars = json.chars();
    while let Some(c) = chars.next() {
        out.push(c);
        if c != '\\' {
            continue;
        }
        match chars.next() {
            Some('u') => {
                out.push('u');
                for _ in 0..4 {
                    if let Some(h) = chars.next() {
                        out.push(h.to_ascii_uppercase());
                    }
                }
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// `SlackMessages.goingResponse` (`SlackMessages.kt:55-59`).
pub fn going_response(office: &str, day_of_week: &str, public_url: &str) -> String {
    format!(
        "Great, see you in {office} on {day_of_week}! :star-struck: If your plans change, please update your answer at {public_url}."
    )
}

/// `SlackMessages.notGoingResponse` (`SlackMessages.kt:61`).
pub fn not_going_response(public_url: &str) -> String {
    format!("Alright :cry: If your plans change, please update your answer at {public_url}.")
}

/// `SlackMessages.errorResponse` (`SlackMessages.kt:63-64`).
pub fn error_response(public_url: &str) -> String {
    format!(
        "Something went wrong processing your response :cry: Please go directly to {public_url} and add your answer there."
    )
}

/// The reply to a click once the attendance is updated (`SlackInteraction.kt:153-166`): the office
/// and the day are cut from the callback id at its **last** `_` (day names have none, office names
/// may), and an "attending" click without an `_` in the callback id is the error reply.
pub fn reply(attending: bool, callback_id: Option<&str>, public_url: &str) -> String {
    if !attending {
        return not_going_response(public_url);
    }
    match callback_id.and_then(|c| c.rsplit_once('_')) {
        Some((office, day)) => going_response(office, day, public_url),
        None => error_response(public_url),
    }
}

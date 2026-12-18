//! U-09: the reminder job on seeded data, through the real `SlackClient` against the harness's
//! fake Slack: the cases of the legacy's `LunchReminderServiceTest` and
//! `AttendancesForSlackbotServiceTest` (the outbound gap of `parity.md`, Q-1-13), D-1-15, D-1-16.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use std::sync::Arc;

use chef::domain::clock::{AmsterdamClock, Clock};
use chef::domain::slack::{SALUTATION, SlackApi, attachments_json};
use chef::integrations::slack::SlackClient;
use chef::jobs::slack_reminders::{run, start};
use chrono::{Days, NaiveDate};
use common::*;
use parity::doubles::slack::{Answer, FakeSlack};
use sqlx::PgPool;
use uuid::Uuid;

fn id(n: u128) -> Uuid {
    uuid_in(0xb000, n)
}

fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 14).unwrap() // a Monday
}

fn plus(n: i64) -> NaiveDate {
    if n >= 0 {
        today().checked_add_days(Days::new(n as u64)).unwrap()
    } else {
        today()
            .checked_sub_days(Days::new(n.unsigned_abs()))
            .unwrap()
    }
}

struct World {
    pool: PgPool,
    slack: FakeSlack,
    client: SlackClient,
}

async fn world(pool: PgPool) -> World {
    apply_legacy_schema(&pool).await;
    seed_office(&pool, id(1), "Rotterdam").await;
    seed_menu(&pool, id(2)).await;
    let slack = FakeSlack::start().await.unwrap();
    let client = SlackClient::new("xoxp-test", &slack.base_url).unwrap();
    World {
        pool,
        slack,
        client,
    }
}

const MEMBERS: &str = r#"{"ok":true,"members":[
    {"id":"U1","deleted":false,"profile":{"email":"Ann@Lunatech.nl"}},
    {"id":"U2","deleted":false,"profile":{"email":"bob@lunatech.nl"}},
    {"id":"U3","deleted":true,"profile":{"email":"cy@lunatech.nl"}},
    {"id":"U4","profile":{}},
    {"id":"U5","deleted":false,"profile":{"email":"dan@lunatech.nl"}}
]}"#;

impl World {
    fn script_ok(&self) {
        self.slack.answer("users.list", MEMBERS);
        self.slack.script(
            "conversations.open",
            vec![Answer::Body(
                200,
                r#"{"ok":true,"channel":{"id":"D-ok"}}"#.into(),
            )],
        );
        self.slack.answer("chat.postMessage", r#"{"ok":true}"#);
    }

    async fn user(
        &self,
        n: u128,
        name: &str,
        email: &str,
        inactive: bool,
        opt_out: bool,
        deleted: bool,
    ) -> Uuid {
        sqlx::query("INSERT INTO users (uuid, name, email_address, is_inactive, opt_out_lunches, is_deleted) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id(n)).bind(name).bind(email).bind(inactive).bind(opt_out).bind(deleted)
            .execute(&self.pool).await.unwrap();
        id(n)
    }

    /// A lunch on `date` and one attendance of `user` on it (answer `yes`).
    async fn lunch(
        &self,
        n: u128,
        date: NaiveDate,
        user: Uuid,
        yes: Option<bool>,
        deleted_lunch: bool,
        deleted_att: bool,
    ) -> Uuid {
        sqlx::query("INSERT INTO schedules (uuid, menu_uuid, date, office_uuid, is_deleted) VALUES ($1, $2, $3, $4, $5)")
            .bind(id(n)).bind(id(2)).bind(date).bind(id(1)).bind(deleted_lunch)
            .execute(&self.pool).await.unwrap();
        sqlx::query("INSERT INTO attendances (uuid, schedule_uuid, user_uuid, is_attending, is_deleted) VALUES ($1, $2, $3, $4, $5)")
            .bind(id(n + 1000)).bind(id(n)).bind(user).bind(yes).bind(deleted_att)
            .execute(&self.pool).await.unwrap();
        id(n + 1000)
    }

    async fn run(&self) -> Result<(), String> {
        run(&self.pool, today(), &self.client).await
    }

    async fn inactive(&self, user: Uuid) -> bool {
        sqlx::query_scalar("SELECT is_inactive FROM users WHERE uuid = $1")
            .bind(user)
            .fetch_one(&self.pool)
            .await
            .unwrap()
    }
}

#[sqlx::test(migrations = false)]
async fn one_message_per_attendance_and_one_conversation_per_user(pool: PgPool) {
    let w = world(pool).await;
    w.script_ok();
    let ann = w
        .user(10, "Ann", "ann@lunatech.nl", false, false, false)
        .await;
    let a1 = w.lunch(20, plus(1), ann, None, false, false).await;
    let a2 = w.lunch(30, plus(2), ann, None, false, false).await;
    w.run().await.unwrap();
    assert_eq!(w.slack.calls_to("users.list").len(), 1);
    let opened = w.slack.calls_to("conversations.open");
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].field("users"), Some("U1"));
    let posts = w.slack.calls_to("chat.postMessage");
    assert_eq!(posts.len(), 2);
    for (p, (a, date)) in posts.iter().zip([(a1, plus(1)), (a2, plus(2))]) {
        assert_eq!(p.field("channel"), Some("D-ok"));
        assert_eq!(p.field("text"), Some(SALUTATION));
        assert_eq!(
            p.field("attachments"),
            Some(attachments_json(a, date, "Rotterdam", "m").as_str())
        );
        assert_eq!(p.authorization.as_deref(), Some("Bearer xoxp-test"));
    }
}

#[sqlx::test(migrations = false)]
async fn the_selection_is_the_legacys(pool: PgPool) {
    let w = world(pool).await;
    // every user below is a member of the workspace: only the selection keeps them out
    w.slack.answer(
        "users.list",
        r#"{"ok":true,"members":[{"id":"U1","profile":{"email":"ann@lunatech.nl"}},{"id":"U2","profile":{"email":"bob@lunatech.nl"}},{"id":"U3","profile":{"email":"dan@lunatech.nl"}},{"id":"U4","profile":{"email":"del@lunatech.nl"}}]}"#,
    );
    w.slack.answer(
        "conversations.open",
        r#"{"ok":true,"channel":{"id":"D-ok"}}"#,
    );
    w.slack.answer("chat.postMessage", r#"{"ok":true}"#);
    let ann = w
        .user(10, "Ann", "ann@lunatech.nl", false, false, false)
        .await;
    let gone = w
        .user(11, "Gone", "dan@lunatech.nl", true, false, false)
        .await;
    let opted = w
        .user(12, "Opt", "bob@lunatech.nl", false, true, false)
        .await;
    let deleted = w
        .user(13, "Del", "del@lunatech.nl", false, false, true)
        .await;
    // in: the two ends of the window, a deleted attendance, a deleted menu and office
    let l0 = w.lunch(20, plus(0), ann, None, false, false).await;
    let l4 = w.lunch(21, plus(4), ann, None, false, false).await;
    let ld = w.lunch(22, plus(2), ann, None, false, true).await;
    sqlx::query("UPDATE menus SET is_deleted = true")
        .execute(&w.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE offices SET is_deleted = true")
        .execute(&w.pool)
        .await
        .unwrap();
    // out: yesterday, day 5, answered yes and no, a deleted lunch, inactive, opted-out, deleted users
    w.lunch(23, plus(-1), ann, None, false, false).await;
    w.lunch(24, plus(5), ann, None, false, false).await;
    w.lunch(25, plus(1), ann, Some(true), false, false).await;
    w.lunch(26, plus(1), ann, Some(false), false, false).await;
    w.lunch(27, plus(1), ann, None, true, false).await;
    w.lunch(28, plus(1), gone, None, false, false).await;
    w.lunch(29, plus(1), opted, None, false, false).await;
    w.lunch(31, plus(1), deleted, None, false, false).await;
    w.run().await.unwrap();
    let sent: Vec<String> = w
        .slack
        .calls_to("chat.postMessage")
        .iter()
        .map(|c| c.field("attachments").unwrap().to_owned())
        .collect();
    // ordered by date: today, day 2 (the deleted attendance is still asked), day 4
    let want = [(l0, plus(0)), (ld, plus(2)), (l4, plus(4))]
        .map(|(a, d)| attachments_json(a, d, "Rotterdam", "m"));
    assert_eq!(sent, want);
}

#[sqlx::test(migrations = false)]
async fn no_slack_match_and_deleted_members_are_skipped_and_emails_match_in_any_case(pool: PgPool) {
    let w = world(pool).await;
    w.script_ok();
    // cy is a deleted Slack account, eve is nowhere, ANN matches `Ann@Lunatech.nl` in any case
    let cy = w
        .user(10, "Cy", "cy@lunatech.nl", false, false, false)
        .await;
    let eve = w
        .user(11, "Eve", "eve@lunatech.nl", false, false, false)
        .await;
    let ann = w
        .user(12, "Ann", "ANN@LUNATECH.NL", false, false, false)
        .await;
    w.lunch(20, plus(1), cy, None, false, false).await;
    w.lunch(21, plus(1), eve, None, false, false).await;
    w.lunch(22, plus(1), ann, None, false, false).await;
    w.run().await.unwrap();
    let opened: Vec<_> = w
        .slack
        .calls_to("conversations.open")
        .iter()
        .map(|c| c.field("users").unwrap().to_owned())
        .collect();
    assert_eq!(opened, ["U1"]);
    assert_eq!(w.slack.calls_to("chat.postMessage").len(), 1);
}

#[sqlx::test(migrations = false)]
async fn two_emails_that_differ_only_in_case_are_two_users_with_a_conversation_each(pool: PgPool) {
    let w = world(pool).await;
    w.script_ok();
    let a = w
        .user(10, "Ann", "ann@lunatech.nl", false, false, false)
        .await;
    let b = w
        .user(11, "Ann2", "Ann@lunatech.nl", false, false, false)
        .await;
    w.lunch(20, plus(1), a, None, false, false).await;
    w.lunch(21, plus(2), b, None, false, false).await;
    w.run().await.unwrap();
    assert_eq!(w.slack.calls_to("conversations.open").len(), 2);
    assert_eq!(w.slack.calls_to("chat.postMessage").len(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_failing_user_does_not_stop_the_others_and_a_false_post_does_not_stop_the_rest(
    pool: PgPool,
) {
    let w = world(pool).await;
    w.slack.answer("users.list", MEMBERS);
    // the first conversation fails (no answer at all), the second works; the first post says not ok
    w.slack.script(
        "conversations.open",
        vec![
            Answer::Drop,
            Answer::Body(200, r#"{"ok":true,"channel":{"id":"D2"}}"#.into()),
        ],
    );
    w.slack.script(
        "chat.postMessage",
        vec![
            Answer::Body(200, r#"{"ok":false,"error":"channel_not_found"}"#.into()),
            Answer::Body(200, r#"{"ok":true}"#.into()),
        ],
    );
    let ann = w
        .user(10, "Ann", "ann@lunatech.nl", false, false, false)
        .await;
    let bob = w
        .user(11, "Bob", "bob@lunatech.nl", false, false, false)
        .await;
    w.lunch(20, plus(1), ann, None, false, false).await;
    w.lunch(21, plus(2), bob, None, false, false).await;
    w.lunch(22, plus(3), bob, None, false, false).await;
    w.run().await.unwrap();
    let posts = w.slack.calls_to("chat.postMessage");
    assert_eq!(posts.len(), 2, "both of Bob's, none of Ann's");
    assert!(posts.iter().all(|p| p.field("channel") == Some("D2")));
}

#[sqlx::test(migrations = false)]
async fn an_open_that_answers_null_posts_nothing_and_the_next_user_goes_on(pool: PgPool) {
    let w = world(pool).await;
    w.slack.answer("users.list", MEMBERS);
    w.slack.script(
        "conversations.open",
        vec![
            Answer::Body(200, r#"{"ok":false,"error":"user_not_found"}"#.into()),
            Answer::Body(200, r#"{"ok":true,"channel":{"id":"D2"}}"#.into()),
        ],
    );
    w.slack.answer("chat.postMessage", r#"{"ok":true}"#);
    let ann = w
        .user(10, "Ann", "ann@lunatech.nl", false, false, false)
        .await;
    let bob = w
        .user(11, "Bob", "bob@lunatech.nl", false, false, false)
        .await;
    w.lunch(20, plus(1), ann, None, false, false).await;
    w.lunch(21, plus(2), bob, None, false, false).await;
    w.run().await.unwrap();
    let posts = w.slack.calls_to("chat.postMessage");
    assert_eq!(posts.len(), 1);
    assert_eq!(posts[0].field("channel"), Some("D2"));
}

#[sqlx::test(migrations = false)]
async fn with_nothing_to_answer_slack_is_not_called_and_the_sync_does_not_run_d_1_16(pool: PgPool) {
    let w = world(pool).await;
    w.script_ok();
    let ghost = w
        .user(10, "Ghost", "ghost@lunatech.nl", false, false, false)
        .await;
    w.lunch(20, plus(1), ghost, Some(true), false, false).await; // answered
    w.run().await.unwrap();
    assert!(w.slack.calls().is_empty());
    assert!(!w.inactive(ghost).await, "not in Slack, but nobody looked");
}

#[sqlx::test(migrations = false)]
async fn an_empty_member_list_ends_the_run_and_changes_nothing(pool: PgPool) {
    let w = world(pool).await;
    w.slack.answer("users.list", r#"{"ok":true,"members":[]}"#);
    let ann = w
        .user(10, "Ann", "ann@lunatech.nl", false, false, false)
        .await;
    w.lunch(20, plus(1), ann, None, false, false).await;
    w.run().await.unwrap();
    assert!(w.slack.calls_to("conversations.open").is_empty());
    assert!(!w.inactive(ann).await);
    // users.list failing (`ok: false`) is the same: logged and empty (D-1-15: one page only)
    w.slack
        .answer("users.list", r#"{"ok":false,"error":"invalid_auth"}"#);
    w.run().await.unwrap();
    assert!(w.slack.calls_to("conversations.open").is_empty());
    assert!(!w.inactive(ann).await);
}

#[sqlx::test(migrations = false)]
async fn the_sync_deactivates_and_reactivates_users_by_their_slack_account(pool: PgPool) {
    let w = world(pool).await;
    w.script_ok();
    let ann = w
        .user(10, "Ann", "ANN@lunatech.nl", false, false, false)
        .await; // in Slack, other case
    let gone = w
        .user(11, "Gone", "gone@lunatech.nl", false, false, false)
        .await; // not in Slack
    let cy = w
        .user(12, "Cy", "cy@lunatech.nl", false, false, false)
        .await; // a deleted Slack account
    let back = w
        .user(13, "Back", "bob@lunatech.nl", true, false, false)
        .await; // inactive, in Slack
    let dan = w
        .user(14, "Dan", "dan@lunatech.nl", false, false, false)
        .await;
    w.lunch(20, plus(1), ann, None, false, false).await;
    w.run().await.unwrap();
    assert!(!w.inactive(ann).await);
    assert!(w.inactive(gone).await);
    assert!(w.inactive(cy).await);
    assert!(!w.inactive(back).await);
    assert!(!w.inactive(dan).await);
}

#[sqlx::test(migrations = false)]
async fn without_a_visible_email_the_sync_is_skipped(pool: PgPool) {
    let w = world(pool).await;
    w.slack.answer("users.list", r#"{"ok":true,"members":[{"id":"U1","deleted":false,"profile":{}},{"id":"U2","profile":{"email":null}}]}"#);
    w.slack
        .answer("conversations.open", r#"{"ok":true,"channel":{"id":"D"}}"#);
    w.slack.answer("chat.postMessage", r#"{"ok":true}"#);
    let ann = w
        .user(10, "Ann", "ann@lunatech.nl", false, false, false)
        .await;
    w.lunch(20, plus(1), ann, None, false, false).await;
    w.run().await.unwrap();
    assert!(
        !w.inactive(ann).await,
        "an empty set is a failing scope, not an empty workspace"
    );
    assert!(w.slack.calls_to("conversations.open").is_empty());
}

#[sqlx::test(migrations = false)]
async fn an_exception_of_users_list_or_of_the_sync_ends_the_run(pool: PgPool) {
    let w = world(pool).await;
    w.script_ok();
    let ann = w
        .user(10, "Ann", "ann@lunatech.nl", false, false, false)
        .await;
    w.lunch(20, plus(1), ann, None, false, false).await;
    // an answer that is not JSON: an exception, the run is over, nothing was sent
    w.slack.answer("users.list", "<html>bad gateway</html>");
    assert!(w.run().await.is_err());
    assert!(w.slack.calls_to("chat.postMessage").is_empty());
    // the sync's write fails: the run ends before any message
    w.slack.answer(
        "users.list",
        r#"{"ok":true,"members":[{"id":"U9","profile":{"email":"other@lunatech.nl"}}]}"#,
    );
    sqlx::query("CREATE FUNCTION refuse() RETURNS trigger AS $$ BEGIN RAISE EXCEPTION 'refused'; END $$ LANGUAGE plpgsql")
        .execute(&w.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER refuse_update BEFORE UPDATE ON users FOR EACH ROW EXECUTE FUNCTION refuse()")
        .execute(&w.pool).await.unwrap();
    assert!(!w.run().await.unwrap_err().is_empty());
    assert!(w.slack.calls_to("chat.postMessage").is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_job_is_scheduled_only_when_enabled_and_a_failing_run_does_not_stop_the_loop(
    pool: PgPool,
) {
    let w = world(pool).await;
    w.script_ok();
    let clock: Arc<dyn Clock> = Arc::new(AmsterdamClock);
    let slack: Arc<dyn SlackApi> = Arc::new(SlackClient::new("t", &w.slack.base_url).unwrap());
    let go =
        |enabled, cron: &str| start(enabled, cron, w.pool.clone(), clock.clone(), slack.clone());
    assert!(go(false, "not a cron").unwrap().is_none());
    assert!(go(true, "0 0 10 * * *").is_err());
    go(true, "0 0 10 ? * MON,TUE").unwrap().unwrap().abort();
    // every second: a reminder for a lunch the real day's window holds
    let real = clock.today();
    let ann = w
        .user(10, "Ann", "ann@lunatech.nl", false, false, false)
        .await;
    w.lunch(
        20,
        real.checked_add_days(Days::new(1)).unwrap(),
        ann,
        None,
        false,
        false,
    )
    .await;
    let task = go(true, "* * * ? * *").unwrap().unwrap();
    let mut sent = false;
    for _ in 0..100 {
        if !w.slack.calls_to("chat.postMessage").is_empty() {
            sent = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    task.abort();
    assert!(sent, "the scheduled job never sent");
}

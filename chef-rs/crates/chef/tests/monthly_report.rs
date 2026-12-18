//! U-08: the monthly job on seeded data and the far clock: the month it asks for, what it mails
//! (the workbook of U-07 for that month), and every way it can fail (nothing is sent, nothing is
//! retried). The real `SmtpMailer` against the recording server is `tests/mail.rs`; here the
//! mailer is a fake that keeps what it was given (a unit test only; the parity proof is the replay).

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use std::sync::{Arc, Mutex};

use chef::domain::BoxFuture;
use chef::domain::clock::{AmsterdamClock, Clock};
use chef::domain::mail::{Mail, MailError, MailSettings, Mailer};
use chef::domain::report::{Workbook, WorkbookError, WorkbookWriter};
use chef::integrations::workbook::XlsxWriter;
use chef::jobs::monthly_report::{run, start};
use chrono::NaiveDate;
use common::*;
use parity::doubles::workbook::dump_xlsx;
use sqlx::PgPool;
use uuid::Uuid;

fn id(n: u128) -> Uuid {
    uuid_in(0x9000, n)
}

fn day(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

#[derive(Default)]
struct Keeper {
    mails: Mutex<Vec<Mail>>,
    fail: bool,
}

impl Mailer for Keeper {
    fn send<'a>(&'a self, mail: &'a Mail) -> BoxFuture<'a, Result<(), MailError>> {
        Box::pin(async move {
            if self.fail {
                return Err(MailError("smtp is down".into()));
            }
            self.mails.lock().unwrap().push(mail.clone());
            Ok(())
        })
    }
}

struct BrokenWriter;

impl WorkbookWriter for BrokenWriter {
    fn write(&self, _: &Workbook) -> Result<Vec<u8>, WorkbookError> {
        Err(WorkbookError("no workbook".into()))
    }
}

fn settings(to: &str) -> MailSettings {
    MailSettings {
        from: "chef@lunatech.nl".into(),
        to: to.into(),
        subject: "Lunatech chef monthly report".into(),
    }
}

/// An office, a menu, a user, and one lunch with the user's yes on `date`.
async fn seed(pool: &PgPool, dates: &[NaiveDate]) {
    apply_legacy_schema(pool).await;
    seed_office(pool, id(1), "Rotterdam").await;
    seed_menu(pool, id(2)).await;
    sqlx::query("INSERT INTO users (uuid, name, email_address, is_deleted) VALUES ($1, 'Ann', 'ann@x.y', false)")
        .bind(id(3))
        .execute(pool)
        .await
        .unwrap();
    for (n, d) in dates.iter().enumerate() {
        let n = n as u128;
        sqlx::query("INSERT INTO schedules (uuid, menu_uuid, date, office_uuid, is_deleted) VALUES ($1, $2, $3, $4, false)")
            .bind(id(10 + n)).bind(id(2)).bind(d).bind(id(1)).execute(pool).await.unwrap();
        sqlx::query("INSERT INTO attendances (uuid, schedule_uuid, user_uuid, is_attending, is_deleted) VALUES ($1, $2, $3, true, false)")
            .bind(id(100 + n)).bind(id(10 + n)).bind(id(3)).execute(pool).await.unwrap();
    }
}

fn sheets(m: &Mail) -> Vec<String> {
    dump_xlsx(&m.attachment.bytes)
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["sheet"].as_str().unwrap().to_owned())
        .collect()
}

#[sqlx::test(migrations = false)]
async fn the_mail_is_the_report_of_the_previous_month(pool: PgPool) {
    // lunches in November, December and January
    seed(
        &pool,
        &[day(2026, 11, 11), day(2026, 12, 15), day(2027, 1, 12)],
    )
    .await;
    let (keeper, w) = (Keeper::default(), XlsxWriter);
    run(&pool, day(2026, 12, 14), &keeper, &w, &settings("a@x.y"))
        .await
        .unwrap();
    {
        let mails = keeper.mails.lock().unwrap();
        assert_eq!(mails.len(), 1);
        let m = &mails[0];
        assert_eq!(m.to, ["a@x.y"]);
        assert_eq!(m.to_name, "Lunatech Chef Reports");
        assert_eq!(m.from, "chef@lunatech.nl");
        assert_eq!(m.subject, "Lunatech chef monthly report");
        assert_eq!(
            m.text,
            "Please find the lunch planner monthly report attached, for the month of NOVEMBER"
        );
        assert_eq!(m.attachment.file_name, "report.xlsx");
        assert_eq!(m.attachment.content_type, "application/vnd.ms-excel");
        assert_eq!(sheets(m), ["Week 46"]);
    }
    // from the 1st of January: December of the year before
    run(&pool, day(2027, 1, 1), &keeper, &w, &settings("a@x.y"))
        .await
        .unwrap();
    // from the 31st of March: February (a shorter month)
    run(&pool, day(2027, 3, 31), &keeper, &w, &settings("a@x.y"))
        .await
        .unwrap();
    let mails = keeper.mails.lock().unwrap();
    assert_eq!(mails.len(), 3);
    assert!(mails[1].text.ends_with("DECEMBER"));
    assert_eq!(sheets(&mails[1]), ["Week 51"]);
    assert!(mails[2].text.ends_with("FEBRUARY"));
    // a month with nobody: the empty workbook is mailed all the same
    assert_eq!(sheets(&mails[2]), ["No attendants"]);
}

#[sqlx::test(migrations = false)]
async fn every_failure_ends_the_run_with_nothing_sent(pool: PgPool) {
    seed(&pool, &[day(2026, 11, 11)]).await;
    let today = day(2026, 12, 14);
    // a recipient the mailer refuses, an empty list, a blank one
    for (to, text) in [
        ("not-an-address", "Invalid TO address: not-an-address"),
        ("", "emailAddressList is required"),
        ("  ", "Email is not valid: missing recipients"),
    ] {
        let keeper = Keeper::default();
        let e = run(&pool, today, &keeper, &XlsxWriter, &settings(to))
            .await
            .unwrap_err();
        assert_eq!(e, text);
        assert!(keeper.mails.lock().unwrap().is_empty());
    }
    // the mailer fails
    let keeper = Keeper {
        fail: true,
        ..Keeper::default()
    };
    let e = run(&pool, today, &keeper, &XlsxWriter, &settings("a@x.y"))
        .await
        .unwrap_err();
    assert_eq!(e, "smtp is down");
    // the workbook cannot be written
    let keeper = Keeper::default();
    let e = run(&pool, today, &keeper, &BrokenWriter, &settings("a@x.y"))
        .await
        .unwrap_err();
    assert_eq!(e, "no workbook");
    assert!(keeper.mails.lock().unwrap().is_empty());
    // the database fails
    sqlx::query("ALTER TABLE attendances RENAME TO attendances_away")
        .execute(&pool)
        .await
        .unwrap();
    let e = run(&pool, today, &keeper, &XlsxWriter, &settings("a@x.y"))
        .await
        .unwrap_err();
    assert!(!e.is_empty());
    assert!(keeper.mails.lock().unwrap().is_empty());
    // today before chrono's first date: no previous month
    assert!(
        run(
            &pool,
            NaiveDate::MIN,
            &keeper,
            &XlsxWriter,
            &settings("a@x.y")
        )
        .await
        .is_err()
    );
}

#[sqlx::test(migrations = false)]
async fn the_job_is_scheduled_only_when_enabled_and_runs_on_the_clocks_day(pool: PgPool) {
    seed(&pool, &[]).await;
    let clock: Arc<dyn Clock> = Arc::new(AmsterdamClock);
    let keeper = Arc::new(Keeper::default());
    let mailer: Arc<dyn Mailer> = keeper.clone();
    let writer: Arc<dyn WorkbookWriter> = Arc::new(XlsxWriter);
    let go = |enabled, cron: &str| {
        start(
            enabled,
            cron,
            pool.clone(),
            clock.clone(),
            mailer.clone(),
            writer.clone(),
            settings("a@x.y"),
        )
    };
    // off (the default): nothing is scheduled, even with an expression Quartz refuses
    assert!(go(false, "not a cron").unwrap().is_none());
    // on with an expression Quartz refuses: no start
    assert!(go(true, "0 0 2 1 * *").is_err());
    assert!(go(true, "").is_err());
    // on with the default: scheduled, and nothing is sent in the next second
    let idle = go(true, "0 0 2 1 * ?").unwrap().unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    assert!(keeper.mails.lock().unwrap().is_empty());
    idle.abort();
    // on with an expression that fires every second: a mail per second, of the real previous month
    let task = go(true, "* * * ? * *").unwrap().unwrap();
    let mut sent = false;
    for _ in 0..100 {
        if !keeper.mails.lock().unwrap().is_empty() {
            sent = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    task.abort();
    assert!(sent, "the scheduled job never sent");
    let (_, month, name) = chef::domain::report::previous_month(clock.today()).unwrap();
    assert!(month >= 1);
    assert!(keeper.mails.lock().unwrap()[0].text.ends_with(name));
}

#[sqlx::test(migrations = false)]
async fn a_failing_run_does_not_stop_the_loop(pool: PgPool) {
    seed(&pool, &[]).await;
    let clock: Arc<dyn Clock> = Arc::new(AmsterdamClock);
    let keeper = Arc::new(Keeper {
        fail: true,
        ..Keeper::default()
    });
    let mailer: Arc<dyn Mailer> = keeper.clone();
    let task = start(
        true,
        "* * * ? * *",
        pool.clone(),
        clock,
        mailer,
        Arc::new(XlsxWriter),
        settings("a@x.y"),
    )
    .unwrap()
    .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(3500)).await;
    assert!(!task.is_finished(), "the loop must survive a failed run");
    task.abort();
}

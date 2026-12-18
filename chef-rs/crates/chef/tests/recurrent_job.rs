//! U-05: what the golden's single run does not cover, on seeded rules and the far clock (2099):
//! the window of D-1-09, what one run makes, D-1-19 (a deleted menu or office), and D-1-13 (no
//! transaction: an error stops the run where it is, an insert that wrote no row is skipped).

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use chef::domain::clock::{AmsterdamClock, Clock};
use chef::jobs::recurrent_schedules::{run, start};
use chef::store::recurrent_schedules::get_interval_date;
use chrono::{Days, NaiveDate};
use common::*;
use sqlx::PgPool;
use std::sync::Arc;
use uuid::Uuid;

fn id(n: u128) -> Uuid {
    uuid_in(0x6000, n)
}

/// The far clock: the job reads the date it is given, never the machine's.
fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2099, 6, 15).unwrap()
}

/// The `n` a seeded rule was made with (its date is today + 2 + n).
fn n_of(rule: Uuid) -> u64 {
    u64::try_from(rule.as_u128() - id(1000).as_u128()).unwrap()
}

fn plus(d: NaiveDate, n: u64) -> NaiveDate {
    d.checked_add_days(Days::new(n)).unwrap()
}

async fn rule(
    pool: &PgPool,
    n: u128,
    menu: Uuid,
    office: Uuid,
    days: i32,
    next: NaiveDate,
) -> Uuid {
    let uuid = id(1000 + n);
    sqlx::query("INSERT INTO recurrent_schedules (uuid, menu_uuid, office_uuid, repetition_days, next_date, is_deleted) VALUES ($1, $2, $3, $4, $5, false)")
        .bind(uuid).bind(menu).bind(office).bind(days).bind(next).execute(pool).await.unwrap();
    uuid
}

async fn next_date(pool: &PgPool, rule: Uuid) -> NaiveDate {
    sqlx::query_scalar("SELECT next_date FROM recurrent_schedules WHERE uuid = $1")
        .bind(rule)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn lunches(pool: &PgPool) -> Vec<NaiveDate> {
    sqlx::query_scalar("SELECT date FROM schedules ORDER BY date")
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn count(pool: &PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Two offices, two menus.
async fn base(pool: &PgPool) -> (Uuid, Uuid, Uuid, Uuid) {
    let (o1, o2, m1, m2) = (id(1), id(2), id(3), id(4));
    seed_office(pool, o1, "O1").await;
    seed_office(pool, o2, "O2").await;
    seed_menu(pool, m1).await;
    seed_menu(pool, m2).await;
    (o1, o2, m1, m2)
}

#[sqlx::test(migrations = false)]
async fn the_window_is_after_today_up_to_today_plus_seven_and_skips_deleted_rules(pool: PgPool) {
    let t = running(pool, "job-window").await;
    let (o1, _, m1, _) = base(&t.pool).await;
    let mut rules = Vec::new();
    for (n, d) in [(1u128, -1i64), (2, 0), (3, 1), (4, 7), (5, 8), (6, 3)] {
        let day = if d >= 0 {
            plus(today(), d.unsigned_abs())
        } else {
            today()
                .checked_sub_days(Days::new(d.unsigned_abs()))
                .unwrap()
        };
        rules.push((n, rule(&t.pool, n, m1, o1, 7, day).await));
    }
    // the sixth is due in the window but deleted
    sqlx::query("UPDATE recurrent_schedules SET is_deleted = true WHERE uuid = $1")
        .bind(rules[5].1)
        .execute(&t.pool)
        .await
        .unwrap();
    assert_eq!(run(&t.pool, today()).await.unwrap(), 2);
    assert_eq!(lunches(&t.pool).await, [plus(today(), 1), plus(today(), 7)]);
    // D-1-09: a rule due today (or earlier) is never in the window; the two that ran moved a week
    assert_eq!(next_date(&t.pool, rules[1].1).await, today());
    assert_eq!(
        next_date(&t.pool, rules[0].1).await,
        today().checked_sub_days(Days::new(1)).unwrap()
    );
    assert_eq!(next_date(&t.pool, rules[2].1).await, plus(today(), 8));
    assert_eq!(next_date(&t.pool, rules[3].1).await, plus(today(), 14));
    assert_eq!(next_date(&t.pool, rules[4].1).await, plus(today(), 8));
}

#[sqlx::test(migrations = false)]
async fn one_run_makes_the_lunch_its_enrolment_its_guest_row_and_moves_the_rule(pool: PgPool) {
    let t = running(pool, "job-run").await;
    let (_, o2, _, m2) = base(&t.pool).await;
    let (a, b, gone) = (id(10), id(11), id(12));
    for u in [a, b, gone] {
        seed_person(&t.pool, u).await;
    }
    sqlx::query("UPDATE users SET is_deleted = true WHERE uuid = $1")
        .bind(gone)
        .execute(&t.pool)
        .await
        .unwrap();
    let r = rule(&t.pool, 1, m2, o2, 14, plus(today(), 3)).await;
    assert_eq!(run(&t.pool, today()).await.unwrap(), 1);
    let l: (Uuid, Uuid, NaiveDate, bool) =
        sqlx::query_as("SELECT menu_uuid, office_uuid, date, is_deleted FROM schedules")
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(l, (m2, o2, plus(today(), 3), false));
    let users: Vec<(Uuid, Option<bool>, bool)> = sqlx::query_as(
        "SELECT user_uuid, is_attending, is_deleted FROM attendances ORDER BY user_uuid",
    )
    .fetch_all(&t.pool)
    .await
    .unwrap();
    assert_eq!(users, [(a, None, false), (b, None, false)]);
    let guest: (i16, bool) =
        sqlx::query_as("SELECT attendances_count, is_deleted FROM external_attendances")
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(guest, (0, false));
    // the rule: the date moved by the interval, nothing else changed
    let after: (Uuid, Uuid, i32, NaiveDate, bool) = sqlx::query_as("SELECT menu_uuid, office_uuid, repetition_days, next_date, is_deleted FROM recurrent_schedules WHERE uuid = $1")
        .bind(r).fetch_one(&t.pool).await.unwrap();
    assert_eq!(after, (m2, o2, 14, plus(today(), 17), false));
    // the same day again: the rule is out of the window, nothing more
    assert_eq!(run(&t.pool, today()).await.unwrap(), 0);
    assert_eq!(count(&t.pool, "SELECT count(*) FROM schedules").await, 1);
}

#[sqlx::test(migrations = false)]
async fn an_interval_of_zero_is_made_again_every_run_and_a_small_negative_one_too(pool: PgPool) {
    let t = running(pool, "job-interval").await;
    let (o1, _, m1, _) = base(&t.pool).await;
    let zero = rule(&t.pool, 1, m1, o1, 0, plus(today(), 2)).await;
    assert_eq!(run(&t.pool, today()).await.unwrap(), 1);
    assert_eq!(run(&t.pool, today()).await.unwrap(), 1);
    assert_eq!(next_date(&t.pool, zero).await, plus(today(), 2));
    assert_eq!(count(&t.pool, "SELECT count(*) FROM schedules").await, 2);
    sqlx::query("UPDATE recurrent_schedules SET is_deleted = true")
        .execute(&t.pool)
        .await
        .unwrap();
    // minus three days from today + 7 is today + 4: still in the window, made again
    let back = rule(&t.pool, 2, m1, o1, -3, plus(today(), 7)).await;
    assert_eq!(run(&t.pool, today()).await.unwrap(), 1);
    assert_eq!(next_date(&t.pool, back).await, plus(today(), 4));
    assert_eq!(run(&t.pool, today()).await.unwrap(), 1);
    assert_eq!(next_date(&t.pool, back).await, plus(today(), 1));
    // minus three from today + 1 is today - 2: out of the window for good
    assert_eq!(run(&t.pool, today()).await.unwrap(), 1);
    assert_eq!(run(&t.pool, today()).await.unwrap(), 0);
}

#[sqlx::test(migrations = false)]
async fn a_deleted_menu_or_office_still_makes_its_lunch_d_1_19(pool: PgPool) {
    let t = running(pool, "job-deleted").await;
    let (o1, o2, m1, m2) = base(&t.pool).await;
    rule(&t.pool, 1, m1, o1, 7, plus(today(), 2)).await;
    rule(&t.pool, 2, m2, o2, 7, plus(today(), 3)).await;
    sqlx::query("UPDATE menus SET is_deleted = true WHERE uuid = $1")
        .bind(m1)
        .execute(&t.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE offices SET is_deleted = true WHERE uuid = $1")
        .bind(o2)
        .execute(&t.pool)
        .await
        .unwrap();
    assert_eq!(run(&t.pool, today()).await.unwrap(), 2);
    assert_eq!(lunches(&t.pool).await, [plus(today(), 2), plus(today(), 3)]);
}

async fn trigger(pool: &PgPool, body: &str, table: &str) {
    trigger_on(pool, body, table, "INSERT").await;
}

async fn trigger_on(pool: &PgPool, body: &str, table: &str, event: &str) {
    let create = format!(
        "CREATE FUNCTION jobtrig() RETURNS trigger AS $$ BEGIN {body} END $$ LANGUAGE plpgsql"
    );
    sqlx::query(sqlx::AssertSqlSafe(create))
        .execute(pool)
        .await
        .unwrap();
    let t = format!(
        "CREATE TRIGGER jobtrig BEFORE {event} ON {table} FOR EACH ROW EXECUTE FUNCTION jobtrig()"
    );
    sqlx::query(sqlx::AssertSqlSafe(t))
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn an_insert_that_writes_no_row_is_logged_and_skipped_and_the_run_goes_on(pool: PgPool) {
    let t = running(pool, "job-skip").await;
    let (o1, _, m1, m2) = base(&t.pool).await;
    rule(&t.pool, 1, m1, o1, 7, plus(today(), 2)).await;
    rule(&t.pool, 2, m2, o1, 7, plus(today(), 3)).await;
    // the rule the database gives first is the one whose lunch is not written: the run must go on
    let order = get_interval_date(&t.pool, today(), plus(today(), 7))
        .await
        .unwrap();
    let (skipped, made) = (&order[0], &order[1]);
    trigger(
        &t.pool,
        &format!(
            "IF NEW.menu_uuid = '{}' THEN RETURN NULL; END IF; RETURN NEW;",
            skipped.menu_uuid
        ),
        "schedules",
    )
    .await;
    assert_eq!(run(&t.pool, today()).await.unwrap(), 1);
    assert_eq!(lunches(&t.pool).await, [made.next_date]);
    // the rule whose lunch was not written is not moved
    assert_eq!(next_date(&t.pool, skipped.uuid).await, skipped.next_date);
    assert_eq!(next_date(&t.pool, made.uuid).await, plus(made.next_date, 7));
}

#[sqlx::test(migrations = false)]
async fn an_error_stops_the_run_where_it_is_and_rolls_nothing_back_d_1_13(pool: PgPool) {
    let t = running(pool, "job-error").await;
    let (o1, o2, m1, m2) = base(&t.pool).await;
    for (n, m, o) in [(1, m1, o1), (2, m2, o1), (3, m1, o2), (4, m2, o2)] {
        rule(
            &t.pool,
            n,
            m,
            o,
            7,
            plus(today(), 2 + u64::try_from(n).unwrap()),
        )
        .await;
    }
    // the database's own order, which the job follows (the query has no ORDER BY)
    let order: Vec<Uuid> = get_interval_date(&t.pool, today(), plus(today(), 7))
        .await
        .unwrap()
        .iter()
        .map(|r| r.uuid)
        .collect();
    assert_eq!(order.len(), 4);
    // the second rule in that order fails with an error
    let failing: (Uuid, Uuid) =
        sqlx::query_as("SELECT menu_uuid, office_uuid FROM recurrent_schedules WHERE uuid = $1")
            .bind(order[1])
            .fetch_one(&t.pool)
            .await
            .unwrap();
    trigger(
        &t.pool,
        &format!("IF NEW.menu_uuid = '{}' AND NEW.office_uuid = '{}' THEN RAISE EXCEPTION 'refused'; END IF; RETURN NEW;", failing.0, failing.1),
        "schedules",
    )
    .await;
    assert!(run(&t.pool, today()).await.is_err());
    // the first rule is done (lunch and moved), the failing one and those after are untouched
    assert_eq!(count(&t.pool, "SELECT count(*) FROM schedules").await, 1);
    assert_eq!(
        next_date(&t.pool, order[0]).await,
        plus(today(), 2 + 7 + n_of(order[0]))
    );
    for r in &order[1..] {
        let d = next_date(&t.pool, *r).await;
        assert!(d <= plus(today(), 7), "{r}: {d}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_failed_enrolment_leaves_the_lunch_and_the_rule_unmoved_so_the_next_run_doubles_it(
    pool: PgPool,
) {
    let t = running(pool, "job-enrol").await;
    let (o1, _, m1, _) = base(&t.pool).await;
    seed_person(&t.pool, id(10)).await;
    let r = rule(&t.pool, 1, m1, o1, 7, plus(today(), 2)).await;
    trigger(&t.pool, "RAISE EXCEPTION 'refused';", "attendances").await;
    assert!(run(&t.pool, today()).await.is_err());
    assert_eq!(count(&t.pool, "SELECT count(*) FROM schedules").await, 1);
    assert_eq!(
        count(&t.pool, "SELECT count(*) FROM external_attendances").await,
        0
    );
    assert_eq!(next_date(&t.pool, r).await, plus(today(), 2));
    sqlx::query("DROP TRIGGER jobtrig ON attendances")
        .execute(&t.pool)
        .await
        .unwrap();
    assert_eq!(run(&t.pool, today()).await.unwrap(), 1);
    assert_eq!(count(&t.pool, "SELECT count(*) FROM schedules").await, 2);
}

#[sqlx::test(migrations = false)]
async fn a_failed_guest_row_or_rule_update_ends_the_run_with_the_earlier_writes_kept(pool: PgPool) {
    let t = running(pool, "job-late-errors").await;
    let (o1, _, m1, _) = base(&t.pool).await;
    seed_person(&t.pool, id(10)).await;
    let r = rule(&t.pool, 1, m1, o1, 7, plus(today(), 2)).await;
    // the guest row refused: the lunch and its enrolment stay, the rule is not moved
    trigger(
        &t.pool,
        "RAISE EXCEPTION 'refused';",
        "external_attendances",
    )
    .await;
    assert!(run(&t.pool, today()).await.is_err());
    assert_eq!(count(&t.pool, "SELECT count(*) FROM schedules").await, 1);
    assert_eq!(count(&t.pool, "SELECT count(*) FROM attendances").await, 1);
    assert_eq!(next_date(&t.pool, r).await, plus(today(), 2));
    sqlx::query("DROP TRIGGER jobtrig ON external_attendances")
        .execute(&t.pool)
        .await
        .unwrap();
    // the rule update refused: lunch, enrolment and guest row exist, the rule stays
    sqlx::query("DROP FUNCTION jobtrig()")
        .execute(&t.pool)
        .await
        .unwrap();
    trigger_on(
        &t.pool,
        "RAISE EXCEPTION 'refused';",
        "recurrent_schedules",
        "UPDATE",
    )
    .await;
    assert!(run(&t.pool, today()).await.is_err());
    assert_eq!(count(&t.pool, "SELECT count(*) FROM schedules").await, 2);
    assert_eq!(
        count(&t.pool, "SELECT count(*) FROM external_attendances").await,
        1
    );
    assert_eq!(next_date(&t.pool, r).await, plus(today(), 2));
}

#[sqlx::test(migrations = false)]
async fn a_next_date_out_of_range_aborts_after_the_lunch_exists_and_no_rules_is_nothing(
    pool: PgPool,
) {
    let t = running(pool, "job-range").await;
    let (o1, _, m1, _) = base(&t.pool).await;
    // no rule at all
    assert_eq!(run(&t.pool, today()).await.unwrap(), 0);
    // chrono's last year is 262142: a rule due there with a long interval cannot move
    let end = NaiveDate::from_ymd_opt(262_142, 12, 20).unwrap();
    let r = rule(&t.pool, 1, m1, o1, 400, plus(end, 3)).await;
    assert!(run(&t.pool, end).await.is_err());
    assert_eq!(count(&t.pool, "SELECT count(*) FROM schedules").await, 1);
    assert_eq!(next_date(&t.pool, r).await, plus(end, 3));
    // today + 7 itself out of range is an error before anything is read
    assert!(run(&t.pool, NaiveDate::MAX).await.is_err());
}

#[sqlx::test(migrations = false)]
async fn the_job_is_scheduled_only_when_enabled_and_an_invalid_cron_refuses_the_start(
    pool: PgPool,
) {
    let t = running(pool, "job-start").await;
    let clock: Arc<dyn Clock> = Arc::new(AmsterdamClock);
    // off (the default): nothing is scheduled, even with an expression Quartz would refuse
    assert!(
        start(false, "not a cron", t.pool.clone(), clock.clone())
            .unwrap()
            .is_none()
    );
    // on with an expression Quartz refuses: no start
    assert!(start(true, "0 0 1 * * *", t.pool.clone(), clock.clone()).is_err());
    assert!(start(true, "", t.pool.clone(), clock.clone()).is_err());
    // on with the default: scheduled
    let default = start(true, "0 0 1 ? * MON", t.pool.clone(), clock.clone()).unwrap();
    default.unwrap().abort();
    // on with an expression that fires every second: the job runs against the real day
    let (o1, _, m1, _) = base(&t.pool).await;
    let in_three_days = clock.today().checked_add_days(Days::new(3)).unwrap();
    let r = rule(&t.pool, 1, m1, o1, 7, in_three_days).await;
    // due tomorrow + 8 days: in the window of a run that thinks it is tomorrow, never in today's
    let in_eight_days = clock.today().checked_add_days(Days::new(8)).unwrap();
    let late = rule(&t.pool, 2, m1, o1, 7, in_eight_days).await;
    let task = start(true, "* * * ? * *", t.pool.clone(), clock)
        .unwrap()
        .unwrap();
    let mut made = false;
    for _ in 0..100 {
        // the rule is moved last: its new date is the sign that the run is over
        if next_date(&t.pool, r).await == plus(in_three_days, 7) {
            made = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    task.abort();
    assert!(made, "the scheduled job never made the lunch");
    assert_eq!(count(&t.pool, "SELECT count(*) FROM schedules").await, 1);
    assert_eq!(next_date(&t.pool, late).await, in_eight_days);
}

#[sqlx::test(migrations = false)]
async fn a_failing_run_does_not_stop_the_loop(pool: PgPool) {
    let t = running(pool, "job-loop").await;
    let clock: Arc<dyn Clock> = Arc::new(AmsterdamClock);
    let (o1, _, m1, _) = base(&t.pool).await;
    rule(&t.pool, 1, m1, o1, 7, plus(clock.today(), 3)).await;
    trigger(&t.pool, "RAISE EXCEPTION 'refused';", "schedules").await;
    let task = start(true, "* * * ? * *", t.pool.clone(), clock)
        .unwrap()
        .unwrap();
    // two or three runs fail, one after the other
    tokio::time::sleep(std::time::Duration::from_millis(3500)).await;
    assert_eq!(count(&t.pool, "SELECT count(*) FROM schedules").await, 0);
    assert!(!task.is_finished(), "the loop must survive a failed run");
    sqlx::query("DROP TRIGGER jobtrig ON schedules")
        .execute(&t.pool)
        .await
        .unwrap();
    let mut made = false;
    for _ in 0..100 {
        if count(&t.pool, "SELECT count(*) FROM schedules").await > 0 {
            made = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    task.abort();
    assert!(made, "the next run never happened");
}

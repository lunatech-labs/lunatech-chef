//! U-07: what the golden does not cover of `GET /reports`, through the real app: the order of the
//! checks (admin first, both parameters parsed, then the missing-parameter 400, then the window),
//! the forms `toInt` accepts, the query (each filter and the `DISTINCT`), D-1-07, D-1-20, D-1-21,
//! the answer (base64, content type), the failures (database, writer).

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use std::collections::BTreeMap;

use chef::domain::report::{Workbook, WorkbookError, WorkbookWriter};
use chrono::NaiveDate;
use common::*;
use parity::doubles::workbook::decode_report_body;
use sqlx::PgPool;
use uuid::Uuid;

const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

fn id(n: u128) -> Uuid {
    uuid_in(0x8000, n)
}

fn day(s: &str) -> NaiveDate {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
}

async fn get(t: &Running, token: &str, path: &str) -> HttpAnswer {
    http_call(&t.addr, "GET", path, Some(token), None, b"").await
}

type Sheets = Vec<(String, BTreeMap<String, String>)>;

/// The sheets of a report answer: the cells by name.
fn sheets(a: &HttpAnswer) -> Sheets {
    assert_eq!(a.status, 200, "{}", a.body);
    decode_report_body(a.body.as_bytes())
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            let cells = s["cells"]
                .as_object()
                .unwrap()
                .iter()
                .map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned()))
                .collect();
            (s["sheet"].as_str().unwrap().to_owned(), cells)
        })
        .collect()
}

async fn report(t: &Running, query: &str) -> HttpAnswer {
    get(t, &t.admin, &format!("/reports{query}")).await
}

fn names(s: &Sheets) -> Vec<&str> {
    s.iter().map(|(n, _)| n.as_str()).collect()
}

async fn user(pool: &PgPool, n: u128, name: &str, deleted: bool) -> Uuid {
    sqlx::query(
        "INSERT INTO users (uuid, name, email_address, is_deleted) VALUES ($1, $2, $3, $4)",
    )
    .bind(id(n))
    .bind(name)
    .bind(format!("u{n}@x.y"))
    .bind(deleted)
    .execute(pool)
    .await
    .unwrap();
    id(n)
}

async fn office(pool: &PgPool, n: u128, city: &str, deleted: bool) -> Uuid {
    sqlx::query("INSERT INTO offices (uuid, city, country, is_deleted) VALUES ($1, $2, 'NL', $3)")
        .bind(id(n))
        .bind(city)
        .bind(deleted)
        .execute(pool)
        .await
        .unwrap();
    id(n)
}

async fn lunch(pool: &PgPool, n: u128, office: Uuid, date: &str, deleted: bool) -> Uuid {
    sqlx::query(
        "INSERT INTO schedules (uuid, menu_uuid, date, office_uuid, is_deleted) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id(n))
    .bind(id(1))
    .bind(day(date))
    .bind(office)
    .bind(deleted)
    .execute(pool)
    .await
    .unwrap();
    id(n)
}

async fn attend(pool: &PgPool, n: u128, lunch: Uuid, user: Uuid, yes: Option<bool>, deleted: bool) {
    sqlx::query(
        "INSERT INTO attendances (uuid, schedule_uuid, user_uuid, is_attending, is_deleted) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(id(n))
    .bind(lunch)
    .bind(user)
    .bind(yes)
    .bind(deleted)
    .execute(pool)
    .await
    .unwrap();
}

async fn guests(pool: &PgPool, n: u128, lunch: Uuid, count: i32, deleted: bool) {
    sqlx::query(
        "INSERT INTO external_attendances (uuid, schedule_uuid, attendances_count, is_deleted) VALUES ($1, $2, $3::int4, $4)",
    )
    .bind(id(n))
    .bind(lunch)
    .bind(count)
    .bind(deleted)
    .execute(pool)
    .await
    .unwrap();
}

async fn base(t: &Running) {
    seed_menu(&t.pool, id(1)).await;
}

fn cell<'a>(s: &'a Sheets, sheet: usize, at: &str) -> &'a str {
    s[sheet].1.get(at).map_or("", String::as_str)
}

#[sqlx::test(migrations = false)]
async fn the_checks_come_in_the_legacys_order(pool: PgPool) {
    let t = running(pool, "rep-order").await;
    // anonymous 401, a normal user 403: before any parameter is read
    let r = http_call(&t.addr, "GET", "/reports?year=x", None, None, b"").await;
    assert_eq!(r.status, 401);
    for q in ["", "?year=x&month=y", "?year=2026&month=13"] {
        let r = get(&t, &t.normal, &format!("/reports{q}")).await;
        assert_eq!(
            (r.status, r.body.as_str()),
            (403, "Administrator rights required"),
            "{q}"
        );
    }
    let text = |a: &HttpAnswer| (a.status, a.body.clone());
    let bad = |s: &str| (400, s.to_owned());
    // nothing, or one of the two (the other absent): the mandatory text
    for q in ["", "?year=2026", "?month=1", "?other=1"] {
        assert_eq!(
            text(&report(&t, q).await),
            bad("Both year and month parameters are mandatory!"),
            "{q}"
        );
    }
    // both parameters are parsed BEFORE the missing one is noticed, year first
    assert_eq!(
        text(&report(&t, "?year=x").await),
        bad("For input string: \"x\"")
    );
    assert_eq!(
        text(&report(&t, "?month=x").await),
        bad("For input string: \"x\"")
    );
    assert_eq!(
        text(&report(&t, "?year=x&month=y").await),
        bad("For input string: \"x\"")
    );
    assert_eq!(
        text(&report(&t, "?year=2026&month=y").await),
        bad("For input string: \"y\"")
    );
    // the window: the month before the year
    assert_eq!(
        text(&report(&t, "?year=1000000000&month=13").await),
        bad("Invalid value for MonthOfYear (valid values 1 - 12): 13")
    );
    assert_eq!(
        text(&report(&t, "?year=1000000000&month=1").await),
        bad("Invalid value for Year (valid values -999999999 - 999999999): 1000000000")
    );
    assert_eq!(
        text(&report(&t, "?year=999999999&month=12").await),
        bad("Invalid value for Year (valid values -999999999 - 999999999): 1000000000")
    );
    let r = report(&t, "?year=999999999&month=11").await;
    assert_eq!(names(&sheets(&r)), ["No attendants"]);
}

#[sqlx::test(migrations = false)]
async fn the_parameters_are_read_as_kotlins_to_int_and_ktors_parameters(pool: PgPool) {
    let t = running(pool, "rep-toint").await;
    let empty = |r: &HttpAnswer| {
        assert_eq!(r.status, 200, "{}", r.body);
        assert_eq!(names(&sheets(r)), ["No attendants"], "{}", r.body);
    };
    // a plus sign, names in any case, the first value of a repeated name, non-ASCII digits
    empty(&report(&t, "?year=%2B2023&month=1").await);
    empty(&report(&t, "?Year=2023&MONTH=1").await);
    empty(&report(&t, "?year=2023&month=1&month=13").await);
    empty(&report(&t, "?year=2023&month=%D9%A1").await); // Arabic-indic one
    empty(&report(&t, "?year=-5&month=1").await);
    for (q, text) in [
        ("?year=&month=1", "For input string: \"\""),
        ("?year=2023&month=+1", "For input string: \" 1\""),
        ("?year=2023&month=1.0", "For input string: \"1.0\""),
        ("?year=-&month=1", "For input string: \"-\""),
        (
            "?year=2147483648&month=1",
            "For input string: \"2147483648\"",
        ),
        (
            "?year=2023&month=13&month=1",
            "Invalid value for MonthOfYear (valid values 1 - 12): 13",
        ),
    ] {
        let r = report(&t, q).await;
        assert_eq!((r.status, r.body.as_str()), (400, text), "{q}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_answer_is_standard_padded_base64_under_the_xlsx_content_type(pool: PgPool) {
    let t = running(pool, "rep-b64").await;
    let r = report(&t, "?year=2026&month=12").await;
    assert_eq!(r.status, 200);
    assert_eq!(r.content_type.as_deref(), Some(XLSX));
    assert!(r.body.len() % 4 == 0 && !r.body.contains(['\n', '\r', ' ']));
    assert!(
        r.body
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=')
    );
    // an xlsx is a zip: "PK" is "UEs" in base64
    assert!(r.body.starts_with("UEs"));
}

#[sqlx::test(migrations = false)]
async fn what_a_report_counts_each_filter_and_the_distinct(pool: PgPool) {
    let t = running(pool, "rep-query").await;
    base(&t).await;
    let (ann, bob) = (
        user(&t.pool, 10, "Ann", false).await,
        user(&t.pool, 11, "Bob", false).await,
    );
    let cy = user(&t.pool, 12, "Cy", true).await; // a deleted user, a live attendance
    let (dan, eve) = (
        user(&t.pool, 13, "Dan", false).await,
        user(&t.pool, 14, "Eve", false).await,
    );
    let (rot, ams, closed) = (
        office(&t.pool, 20, "Rotterdam", false).await,
        office(&t.pool, 21, "Amsterdam", false).await,
        office(&t.pool, 22, "Closed", true).await,
    );
    // the month is December 2026; the bounds are inclusive
    let first = lunch(&t.pool, 30, rot, "2026-12-01", false).await;
    let last = lunch(&t.pool, 31, rot, "2026-12-31", false).await;
    let before = lunch(&t.pool, 32, rot, "2026-11-30", false).await;
    let after = lunch(&t.pool, 33, rot, "2027-01-01", false).await;
    for (n, l) in [(40, first), (41, last), (42, before), (43, after)] {
        attend(&t.pool, n, l, ann, Some(true), false).await;
    }
    // a deleted lunch, a deleted office and a deleted guest row still count; not so a deleted
    // attendance, "no", and an unanswered one
    let gone = lunch(&t.pool, 34, rot, "2026-12-08", true).await;
    attend(&t.pool, 44, gone, bob, Some(true), false).await;
    let shut = lunch(&t.pool, 35, closed, "2026-12-09", false).await;
    attend(&t.pool, 45, shut, bob, Some(true), false).await;
    guests(&t.pool, 46, shut, 4, true).await;
    let mixed = lunch(&t.pool, 36, ams, "2026-12-10", false).await;
    attend(&t.pool, 47, mixed, ann, Some(true), true).await; // deleted
    attend(&t.pool, 48, mixed, bob, Some(false), false).await; // no
    attend(&t.pool, 49, mixed, dan, None, false).await; // not answered
    attend(&t.pool, 50, mixed, cy, Some(true), false).await; // a deleted user's live row
    attend(&t.pool, 51, mixed, eve, Some(true), false).await;
    let s = sheets(&report(&t, "?year=2026&month=12").await);
    // weeks, in the order the dates appear: 1 Dec is week 49, 8-10 Dec week 50, 31 Dec week 53
    assert_eq!(names(&s), ["Week 49", "Week 50", "Week 53"]);
    assert_eq!(
        cell(&s, 0, "A3"),
        "Rotterdam (2026-12-01): 1 internal attendees"
    );
    assert_eq!(cell(&s, 0, "A5"), "Ann");
    assert_eq!(
        cell(&s, 2, "A3"),
        "Rotterdam (2026-12-31): 1 internal attendees"
    );
    // week 50: the blocks sort by city, not date: Amsterdam (10th), Closed (9th), Rotterdam (8th)
    assert_eq!(
        cell(&s, 1, "A3"),
        "Amsterdam (2026-12-10): 2 internal attendees"
    );
    assert_eq!(cell(&s, 1, "A5"), "Cy");
    assert_eq!(cell(&s, 1, "A6"), "Eve");
    assert_eq!(
        cell(&s, 1, "D3"),
        "Closed (2026-12-09): 1 internal attendees"
    );
    assert_eq!(
        cell(&s, 1, "E3"),
        "Closed (2026-12-09): 4 external attendees"
    );
    assert_eq!(
        cell(&s, 1, "G3"),
        "Rotterdam (2026-12-08): 1 internal attendees"
    );
    assert_eq!(cell(&s, 1, "G5"), "Bob");
    assert!(!s[1].1.values().any(|v| v == "Dan"));
    // Bob appears twice in week 50 (the deleted lunch and the closed office), Ann not at all there
    assert_eq!(s[1].1.values().filter(|v| *v == "Bob").count(), 2);
    assert!(!s[1].1.values().any(|v| v == "Ann"));
}

#[sqlx::test(migrations = false)]
async fn two_guest_rows_two_lunches_and_the_distinct_d_1_07(pool: PgPool) {
    let t = running(pool, "rep-d107").await;
    base(&t).await;
    let (ann, bob) = (
        user(&t.pool, 10, "Ann", false).await,
        user(&t.pool, 11, "Bob", false).await,
    );
    let rot = office(&t.pool, 20, "Rotterdam", false).await;
    let rot2 = office(&t.pool, 21, "Rotterdam", false).await; // a second office of the city
    // two lunches in one city on one day: one block, the guest count of the FIRST row (by name)
    let (a, b) = (
        lunch(&t.pool, 30, rot, "2026-12-15", false).await,
        lunch(&t.pool, 31, rot2, "2026-12-15", false).await,
    );
    attend(&t.pool, 40, a, bob, Some(true), false).await;
    attend(&t.pool, 41, b, ann, Some(true), false).await;
    guests(&t.pool, 42, a, 7, false).await;
    guests(&t.pool, 43, b, 2, false).await;
    let s = sheets(&report(&t, "?year=2026&month=12").await);
    assert_eq!(s.len(), 1);
    assert_eq!(
        cell(&s, 0, "A3"),
        "Rotterdam (2026-12-15): 2 internal attendees"
    );
    assert_eq!(
        cell(&s, 0, "B3"),
        "Rotterdam (2026-12-15): 2 external attendees"
    );
    assert_eq!(cell(&s, 0, "C3"), "Total: 4");
    assert_eq!((cell(&s, 0, "A5"), cell(&s, 0, "A6")), ("Ann", "Bob"));
    // the same user twice at one lunch: one row (DISTINCT)
    attend(&t.pool, 44, b, ann, Some(true), false).await;
    let s = sheets(&report(&t, "?year=2026&month=12").await);
    assert_eq!(
        cell(&s, 0, "A3"),
        "Rotterdam (2026-12-15): 2 internal attendees"
    );
}

#[sqlx::test(migrations = false)]
async fn a_lunch_with_two_guest_rows_gives_one_row_per_distinct_count(pool: PgPool) {
    let t = running(pool, "rep-guests").await;
    base(&t).await;
    let ann = user(&t.pool, 10, "Ann", false).await;
    let rot = office(&t.pool, 20, "Rotterdam", false).await;
    let l = lunch(&t.pool, 30, rot, "2026-12-15", false).await;
    attend(&t.pool, 40, l, ann, Some(true), false).await;
    // no guest row: 0
    let s = sheets(&report(&t, "?year=2026&month=12").await);
    assert_eq!(
        cell(&s, 0, "B3"),
        "Rotterdam (2026-12-15): 0 external attendees"
    );
    assert_eq!(cell(&s, 0, "C3"), "Total: 1");
    // two rows with the same count: one result row
    guests(&t.pool, 41, l, 3, false).await;
    guests(&t.pool, 42, l, 3, false).await;
    let s = sheets(&report(&t, "?year=2026&month=12").await);
    assert_eq!(
        cell(&s, 0, "A3"),
        "Rotterdam (2026-12-15): 1 internal attendees"
    );
    assert_eq!(
        cell(&s, 0, "B3"),
        "Rotterdam (2026-12-15): 3 external attendees"
    );
    // a third with another count: Ann is two result rows, counted twice
    guests(&t.pool, 43, l, 5, false).await;
    let s = sheets(&report(&t, "?year=2026&month=12").await);
    assert_eq!(
        cell(&s, 0, "A3"),
        "Rotterdam (2026-12-15): 2 internal attendees"
    );
    assert_eq!(
        cell(&s, 0, "B3"),
        "Rotterdam (2026-12-15): 3 external attendees"
    );
    assert_eq!(cell(&s, 0, "C3"), "Total: 5");
    assert_eq!((cell(&s, 0, "A5"), cell(&s, 0, "A6")), ("Ann", "Ann"));
}

#[sqlx::test(migrations = false)]
async fn a_lunch_nobody_said_yes_to_is_left_out_with_its_guests_d_1_20(pool: PgPool) {
    let t = running(pool, "rep-d120").await;
    base(&t).await;
    let ann = user(&t.pool, 10, "Ann", false).await;
    let rot = office(&t.pool, 20, "Rotterdam", false).await;
    let l = lunch(&t.pool, 30, rot, "2026-12-15", false).await;
    attend(&t.pool, 40, l, ann, Some(false), false).await;
    guests(&t.pool, 41, l, 4, false).await;
    let s = sheets(&report(&t, "?year=2026&month=12").await);
    assert_eq!(names(&s), ["No attendants"]);
    assert!(s[0].1.is_empty());
}

#[sqlx::test(migrations = false)]
async fn january_opens_on_week_53_then_1_and_the_names_follow_the_query_order(pool: PgPool) {
    let t = running(pool, "rep-weeks").await;
    base(&t).await;
    let (b, a) = (
        user(&t.pool, 10, "Bob", false).await,
        user(&t.pool, 11, "Ann", false).await,
    );
    let rot = office(&t.pool, 20, "Rotterdam", false).await;
    for (n, d) in [(30, "2027-01-12"), (31, "2027-01-01"), (32, "2027-01-05")] {
        let l = lunch(&t.pool, n, rot, d, false).await;
        attend(&t.pool, n + 10, l, b, Some(true), false).await;
        attend(&t.pool, n + 20, l, a, Some(true), false).await;
    }
    let s = sheets(&report(&t, "?year=2027&month=1").await);
    assert_eq!(names(&s), ["Week 53", "Week 1", "Week 2"]);
    assert_eq!(cell(&s, 0, "B1"), "53");
    assert_eq!(cell(&s, 1, "A1"), "Week number:");
    assert_eq!((cell(&s, 1, "A5"), cell(&s, 1, "A6")), ("Ann", "Bob"));
    // the same lunches, asked for in the month before: nothing
    let s = sheets(&report(&t, "?year=2026&month=12").await);
    assert_eq!(names(&s), ["No attendants"]);
}

#[sqlx::test(migrations = false)]
async fn a_deleted_user_loses_the_past_months_too_d_1_21(pool: PgPool) {
    let t = running(pool, "rep-d121").await;
    base(&t).await;
    let (ann, bob) = (
        user(&t.pool, 10, "Ann", false).await,
        user(&t.pool, 11, "Bob", false).await,
    );
    let rot = office(&t.pool, 20, "Rotterdam", false).await;
    let l = lunch(&t.pool, 30, rot, "2026-11-11", false).await;
    attend(&t.pool, 40, l, ann, Some(true), false).await;
    attend(&t.pool, 41, l, bob, Some(true), false).await;
    let s = sheets(&report(&t, "?year=2026&month=11").await);
    assert_eq!(
        cell(&s, 0, "A3"),
        "Rotterdam (2026-11-11): 2 internal attendees"
    );
    // the route that deletes the user marks their attendances deleted (U-03)
    let normal: Uuid = {
        let me = |tok: String| {
            let t = &t;
            async move {
                let a = get(t, &tok, "/me").await;
                json_of(&a)["uuid"]
                    .as_str()
                    .unwrap()
                    .parse::<Uuid>()
                    .unwrap()
            }
        };
        me(t.normal.clone()).await
    };
    let l2 = lunch(&t.pool, 31, rot, "2026-11-12", false).await;
    attend(&t.pool, 42, l2, normal, Some(true), false).await;
    let r = http_call(
        &t.addr,
        "DELETE",
        &format!("/users/{normal}"),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    assert_eq!(r.status, 200, "{}", r.body);
    let s = sheets(&report(&t, "?year=2026&month=11").await);
    // the deleted user's attendance is gone from the past month, the others stay
    assert_eq!(
        cell(&s, 0, "A3"),
        "Rotterdam (2026-11-11): 2 internal attendees"
    );
    assert!(
        s.iter()
            .all(|(_, c)| c.values().all(|v| !v.contains("2026-11-12")))
    );
}

#[sqlx::test(migrations = false)]
async fn a_database_failure_is_a_400_with_the_message_as_text(pool: PgPool) {
    let t = running(pool, "rep-db").await;
    sqlx::query("ALTER TABLE attendances RENAME TO attendances_away")
        .execute(&t.pool)
        .await
        .unwrap();
    let r = report(&t, "?year=2026&month=12").await;
    assert_eq!(r.status, 400);
    assert!(r.content_type.unwrap().starts_with("text/plain"));
    assert!(!r.body.is_empty());
}

struct Failing;

impl WorkbookWriter for Failing {
    fn write(&self, _: &Workbook) -> Result<Vec<u8>, WorkbookError> {
        Err(WorkbookError("no workbook today".into()))
    }
}

#[sqlx::test(migrations = false)]
async fn a_writer_failure_is_a_400_with_its_message_as_text(pool: PgPool) {
    let t = running_with(pool, "rep-writer", |s| {
        s.workbook = std::sync::Arc::new(Failing)
    })
    .await;
    let r = report(&t, "?year=2026&month=12").await;
    assert_eq!((r.status, r.body.as_str()), (400, "no workbook today"),);
}

#[sqlx::test(migrations = false)]
async fn names_are_written_as_they_are_stored(pool: PgPool) {
    let t = running(pool, "rep-names").await;
    base(&t).await;
    let rot = office(&t.pool, 20, "Rotterdam", false).await;
    let l = lunch(&t.pool, 30, rot, "2026-12-15", false).await;
    let stored = [" lead", "trail ", "A & <B>", "Éloïse \u{1F600}"];
    for (n, name) in stored.iter().enumerate() {
        let u = user(&t.pool, 10 + n as u128, name, false).await;
        attend(&t.pool, 40 + n as u128, l, u, Some(true), false).await;
    }
    let s = sheets(&report(&t, "?year=2026&month=12").await);
    // the database orders the names: it is the legacy's `ORDER BY name`
    let mut shown: Vec<&str> = (5..9).map(|r| cell(&s, 0, &format!("A{r}"))).collect();
    shown.sort_unstable();
    let mut want = stored.to_vec();
    want.sort_unstable();
    assert_eq!(shown, want);
}

//! U-06: what the golden does not cover, through the real app: the order of the checks of the two
//! attendance routes (own or admin, inside the handler), D-1-14 (anyone reads anyone's attendances
//! and sets any guest count), NULL read as "not joining", the filters and parse order of the four
//! views, who is joining, the smallint of the guest count, database failures.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use chrono::{Datelike, Duration, NaiveDate};
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

const JSON: Option<&str> = Some("application/json");

fn id(n: u128) -> Uuid {
    uuid_in(0x7000, n)
}

fn today() -> NaiveDate {
    capture_day()
}

fn day(offset: i64) -> NaiveDate {
    today() + Duration::days(offset)
}

fn ymd(d: NaiveDate) -> Value {
    json!([d.year(), d.month(), d.day()])
}

async fn get(t: &Running, token: &str, path: &str) -> HttpAnswer {
    http_call(&t.addr, "GET", path, Some(token), None, b"").await
}

async fn call(t: &Running, method: &str, token: &str, path: &str, body: &Value) -> HttpAnswer {
    http_call(
        &t.addr,
        method,
        path,
        Some(token),
        JSON,
        body.to_string().as_bytes(),
    )
    .await
}

/// The first `/me` of the normal and the admin user: their uuids.
async fn login(t: &Running) -> (Uuid, Uuid) {
    let n = json_of(&get(t, &t.normal, "/me").await);
    let a = json_of(&get(t, &t.admin, "/me").await);
    (
        n["uuid"].as_str().unwrap().parse().unwrap(),
        a["uuid"].as_str().unwrap().parse().unwrap(),
    )
}

async fn count(pool: &PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Two offices, a menu.
async fn base(pool: &PgPool) -> (Uuid, Uuid, Uuid) {
    let (o1, o2, m1) = (id(1), id(2), id(3));
    seed_office(pool, o1, "O1").await;
    seed_office(pool, o2, "O2").await;
    seed_menu(pool, m1).await;
    (o1, o2, m1)
}

/// The key order of the first object of a JSON array, as written (a parsed `Value` sorts them).
fn first_keys(body: &str) -> Vec<String> {
    let (mut keys, mut cur) = (Vec::new(), String::new());
    let (mut depth, mut in_str, mut esc, mut key_next) = (0, false, false, false);
    for c in body.chars() {
        if in_str {
            match (esc, c) {
                (true, _) => {
                    esc = false;
                    cur.push(c);
                }
                (false, '\\') => esc = true,
                (false, '"') => {
                    in_str = false;
                    if key_next && depth == 2 {
                        keys.push(cur.clone());
                    }
                    key_next = false;
                }
                _ => cur.push(c),
            }
            continue;
        }
        match c {
            '"' => {
                in_str = true;
                cur.clear();
            }
            '{' | '[' => {
                depth += 1;
                key_next = c == '{' && depth == 2;
            }
            '}' | ']' => {
                if depth == 2 && c == '}' {
                    return keys;
                }
                depth -= 1;
            }
            ',' if depth == 2 => key_next = true,
            _ => {}
        }
    }
    keys
}

/// A lunch with one attendance of `user` (uuid + 1, attending) and one guest row (uuid + 2, 2).
async fn lunch(
    pool: &PgPool,
    n: u128,
    office: Uuid,
    menu: Uuid,
    date: NaiveDate,
    user: Uuid,
) -> Uuid {
    let uuid = id(n * 100);
    seed_lunch(pool, uuid, office, menu, date, false, user).await;
    uuid
}

fn att(lunch: Uuid) -> Uuid {
    Uuid::from_u128(lunch.as_u128() + 1)
}

fn guest(lunch: Uuid) -> Uuid {
    Uuid::from_u128(lunch.as_u128() + 2)
}

#[sqlx::test(migrations = false)]
async fn a_post_checks_the_body_before_ownership_and_makes_a_new_row_each_time(pool: PgPool) {
    let t = running(pool, "att-post").await;
    let (o1, _, m1) = base(&t.pool).await;
    let (normal, admin) = login(&t).await;
    let other = id(50);
    seed_person(&t.pool, other).await;
    let l = lunch(&t.pool, 1, o1, m1, day(2), other).await;
    let body = |user: Uuid| json!({"scheduleUuid": l, "userUuid": user, "isAttending": true});
    // a bad body is a 400 text for a non-admin, whoever the attendance would belong to
    let r = http_call(
        &t.addr,
        "POST",
        "/attendances",
        Some(&t.normal),
        JSON,
        b"not json",
    )
    .await;
    assert_eq!(r.status, 400);
    assert!(r.content_type.unwrap().starts_with("text/plain"));
    let r = call(
        &t,
        "POST",
        &t.normal,
        "/attendances",
        &json!({"scheduleUuid": l, "userUuid": admin}),
    )
    .await;
    // a missing boolean is `false` for the legacy's decoder (checked in U-00d): the body is
    // accepted and the 403 follows
    assert_eq!(r.status, 403);
    let r = call(
        &t,
        "POST",
        &t.normal,
        "/attendances",
        &json!({"scheduleUuid": l}),
    )
    .await;
    assert_eq!(r.status, 400, "a missing uuid is a body error");
    // someone else's: 403 text; own: 201; an admin for anyone: 201
    let r = call(&t, "POST", &t.normal, "/attendances", &body(admin)).await;
    assert_eq!(
        (r.status, r.body.as_str()),
        (403, "Administrator rights required")
    );
    let r = call(&t, "POST", &t.normal, "/attendances", &body(normal)).await;
    assert_eq!((r.status, r.body.as_str()), (201, ""));
    assert_eq!(
        call(&t, "POST", &t.admin, "/attendances", &body(normal))
            .await
            .status,
        201
    );
    assert_eq!(
        call(&t, "POST", &t.admin, "/attendances", &body(other))
            .await
            .status,
        201
    );
    // no unique key: two rows for the same user and lunch
    let rows = count(&t.pool, &format!("SELECT count(*) FROM attendances WHERE user_uuid = '{normal}' AND schedule_uuid = '{l}'")).await;
    assert_eq!(rows, 2);
    // an unknown lunch or user is the foreign key: 400 text, nothing written
    let before = count(&t.pool, "SELECT count(*) FROM attendances").await;
    let r = call(
        &t,
        "POST",
        &t.admin,
        "/attendances",
        &json!({"scheduleUuid": id(99), "userUuid": normal, "isAttending": false}),
    )
    .await;
    assert_eq!(r.status, 400);
    assert!(!r.body.is_empty());
    assert_eq!(
        count(&t.pool, "SELECT count(*) FROM attendances").await,
        before
    );
}

#[sqlx::test(migrations = false)]
async fn a_put_checks_uuid_then_existence_then_ownership_then_the_body(pool: PgPool) {
    let t = running(pool, "att-put").await;
    let (o1, _, m1) = base(&t.pool).await;
    let (normal, admin) = login(&t).await;
    let (mine, theirs) = (
        lunch(&t.pool, 1, o1, m1, day(2), normal).await,
        lunch(&t.pool, 2, o1, m1, day(3), admin).await,
    );
    let put = |token: &'static str, path: String, body: &'static [u8]| {
        let t = &t;
        let token = if token == "normal" {
            t.normal.clone()
        } else {
            t.admin.clone()
        };
        async move { http_call(&t.addr, "PUT", &path, Some(&token), JSON, body).await }
    };
    // the uuid first (400 text), then 404 for an unknown, whatever the body
    let r = put("normal", "/attendances/zz".into(), b"garbage").await;
    assert_eq!((r.status, r.body.as_str()), (400, "Invalid UUID"));
    assert!(r.content_type.unwrap().starts_with("text/plain"));
    let r = put("normal", format!("/attendances/{}", id(98)), b"garbage").await;
    assert_eq!((r.status, r.body.as_str()), (404, ""));
    // someone else's: 403 before the body is read; own: the body is then read (400 text)
    let r = put(
        "normal",
        format!("/attendances/{}", att(theirs)),
        b"garbage",
    )
    .await;
    assert_eq!(
        (r.status, r.body.as_str()),
        (403, "Administrator rights required")
    );
    let r = put("normal", format!("/attendances/{}", att(mine)), b"garbage").await;
    assert_eq!(r.status, 400);
    assert!(!r.body.is_empty());
    let r = put(
        "normal",
        format!("/attendances/{}", att(mine)),
        br#"{"isAttending": "maybe"}"#,
    )
    .await;
    assert_eq!(r.status, 400, "not a boolean");
    // own: 200 and only is_attending changes; an admin for anyone
    let r = put(
        "normal",
        format!("/attendances/{}", att(mine)),
        br#"{"isAttending": false}"#,
    )
    .await;
    assert_eq!((r.status, r.body.as_str()), (200, ""));
    let row: (Uuid, Uuid, Option<bool>, bool) = sqlx::query_as("SELECT schedule_uuid, user_uuid, is_attending, is_deleted FROM attendances WHERE uuid = $1")
        .bind(att(mine)).fetch_one(&t.pool).await.unwrap();
    assert_eq!(row, (mine, normal, Some(false), false));
    assert_eq!(
        put(
            "admin",
            format!("/attendances/{}", att(mine)),
            br#"{"isAttending": true}"#
        )
        .await
        .status,
        200
    );
    assert_eq!(
        put(
            "admin",
            format!("/attendances/{}", att(theirs)),
            br#"{"isAttending": false}"#
        )
        .await
        .status,
        200
    );
    // a deleted attendance and a NULL one are found and updated (no filter)
    sqlx::query("UPDATE attendances SET is_deleted = true, is_attending = NULL WHERE uuid = $1")
        .bind(att(mine))
        .execute(&t.pool)
        .await
        .unwrap();
    assert_eq!(
        put(
            "normal",
            format!("/attendances/{}", att(mine)),
            br#"{"isAttending": true}"#
        )
        .await
        .status,
        200
    );
    let row: (Option<bool>, bool) =
        sqlx::query_as("SELECT is_attending, is_deleted FROM attendances WHERE uuid = $1")
            .bind(att(mine))
            .fetch_one(&t.pool)
            .await
            .unwrap();
    assert_eq!(row, (Some(true), true));
}

#[sqlx::test(migrations = false)]
async fn any_signed_in_user_sets_any_guest_count_d_1_14_within_sixteen_bits(pool: PgPool) {
    let t = running(pool, "att-guest").await;
    let (o1, _, m1) = base(&t.pool).await;
    let (_, admin) = login(&t).await;
    let l = lunch(&t.pool, 1, o1, m1, day(2), admin).await;
    let put = |path: String, body: Value| {
        let t = &t;
        async move { call(t, "PUT", &t.normal, &path, &body).await }
    };
    let r = put(
        format!("/externalAttendances/{}", guest(l)),
        json!({"attendancesCount": 7}),
    )
    .await;
    assert_eq!((r.status, r.body.as_str()), (200, ""));
    assert_eq!(
        count(
            &t.pool,
            &format!(
                "SELECT attendances_count::bigint FROM external_attendances WHERE uuid = '{}'",
                guest(l)
            )
        )
        .await,
        7
    );
    // a negative count is accepted; 32767 and -32768 are the column's ends
    for n in [-5, 32767, -32768, 0] {
        let r = put(
            format!("/externalAttendances/{}", guest(l)),
            json!({"attendancesCount": n}),
        )
        .await;
        assert_eq!(r.status, 200, "{n}");
    }
    // out of 16 bits: the database's error, a 400 text, the value unchanged
    for n in [32768, -32769, 100_000] {
        let r = put(
            format!("/externalAttendances/{}", guest(l)),
            json!({"attendancesCount": n}),
        )
        .await;
        assert_eq!(r.status, 400, "{n}");
        assert!(r.content_type.unwrap().starts_with("text/plain"));
    }
    assert_eq!(
        count(
            &t.pool,
            &format!(
                "SELECT attendances_count::bigint FROM external_attendances WHERE uuid = '{}'",
                guest(l)
            )
        )
        .await,
        0
    );
    // uuid before body; unknown 500 empty; a deleted guest row is updated too
    let r = put(
        "/externalAttendances/zz".into(),
        json!({"attendancesCount": 1}),
    )
    .await;
    assert_eq!((r.status, r.body.as_str()), (400, "Invalid UUID"));
    let r = http_call(
        &t.addr,
        "PUT",
        "/externalAttendances/zz",
        Some(&t.normal),
        JSON,
        b"garbage",
    )
    .await;
    assert_eq!(r.body, "Invalid UUID");
    let r = put(
        format!("/externalAttendances/{}", id(98)),
        json!({"attendancesCount": 1}),
    )
    .await;
    assert_eq!((r.status, r.body.as_str()), (500, ""));
    let r = put(
        format!("/externalAttendances/{}", guest(l)),
        json!({"attendancesCount": "x"}),
    )
    .await;
    assert_eq!(r.status, 400);
    sqlx::query("UPDATE external_attendances SET is_deleted = true")
        .execute(&t.pool)
        .await
        .unwrap();
    assert_eq!(
        put(
            format!("/externalAttendances/{}", guest(l)),
            json!({"attendancesCount": 9})
        )
        .await
        .status,
        200
    );
}

#[sqlx::test(migrations = false)]
async fn the_attendance_view_is_open_to_all_filtered_ordered_and_reads_null_as_false(pool: PgPool) {
    let t = running(pool, "att-view").await;
    let (o1, o2, m1) = base(&t.pool).await;
    let (_, admin) = login(&t).await;
    // the admin's attendances: three lunches, one at another office, one NULL, one deleted attendance
    let (a, b, c, d) = (
        lunch(&t.pool, 1, o1, m1, day(1), admin).await,
        lunch(&t.pool, 2, o1, m1, day(-3), admin).await,
        lunch(&t.pool, 3, o2, m1, day(5), admin).await,
        lunch(&t.pool, 4, o1, m1, day(9), admin).await,
    );
    sqlx::query("UPDATE attendances SET is_attending = NULL WHERE uuid = $1")
        .bind(att(a))
        .execute(&t.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE attendances SET is_deleted = true WHERE uuid = $1")
        .bind(att(d))
        .execute(&t.pool)
        .await
        .unwrap();
    let uuids = |r: &HttpAnswer| -> Vec<Value> {
        json_of(r)
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["uuid"].clone())
            .collect()
    };
    // D-1-14: a normal user reads the admin's; newest first; the deleted attendance is hidden
    let all = get(
        &t,
        &t.normal,
        &format!("/attendancesWithScheduleInfo/{admin}"),
    )
    .await;
    assert_eq!(uuids(&all), [json!(att(c)), json!(att(a)), json!(att(b))]);
    // the shape: key order, the city, NULL as false, the date as an array, the menu with dishes
    assert_eq!(
        first_keys(&all.body),
        [
            "uuid",
            "userUuid",
            "scheduleUuid",
            "menu",
            "date",
            "office",
            "isAttending"
        ]
    );
    let first = &json_of(&all)[0];
    assert_eq!(
        (
            first["office"].clone(),
            first["isAttending"].clone(),
            first["date"].clone()
        ),
        (json!("O2"), json!(true), ymd(day(5)))
    );
    assert_eq!(
        json_of(&all)[1]["isAttending"],
        false,
        "NULL is not joining (R-1-02)"
    );
    assert_eq!(
        first["menu"],
        json!({"uuid": m1, "name": "m", "dishes": []})
    );
    // filters: fromdate inclusive, office, both
    let from = format!("/attendancesWithScheduleInfo/{admin}?fromdate={}", day(1));
    assert_eq!(
        uuids(&get(&t, &t.normal, &from).await),
        [json!(att(c)), json!(att(a))]
    );
    let off = format!("/attendancesWithScheduleInfo/{admin}?office={o1}");
    assert_eq!(
        uuids(&get(&t, &t.normal, &off).await),
        [json!(att(a)), json!(att(b))]
    );
    let both = format!(
        "/attendancesWithScheduleInfo/{admin}?FROMDATE={}&office={o1}",
        day(1)
    );
    assert_eq!(uuids(&get(&t, &t.normal, &both).await), [json!(att(a))]);
    // a deleted lunch still shows (no filter on it), and so do a deleted menu and a deleted office
    sqlx::query("UPDATE schedules SET is_deleted = true WHERE uuid = $1")
        .bind(a)
        .execute(&t.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE menus SET is_deleted = true")
        .execute(&t.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE offices SET is_deleted = true")
        .execute(&t.pool)
        .await
        .unwrap();
    assert_eq!(
        uuids(
            &get(
                &t,
                &t.normal,
                &format!("/attendancesWithScheduleInfo/{admin}")
            )
            .await
        )
        .len(),
        3
    );
    // nobody's: an empty list
    let r = get(
        &t,
        &t.normal,
        &format!("/attendancesWithScheduleInfo/{}", id(97)),
    )
    .await;
    assert_eq!((r.status, r.body.as_str()), (200, "[]"));
}

#[sqlx::test(migrations = false)]
async fn the_views_parse_fromdate_then_office_then_the_user_without_a_try(pool: PgPool) {
    let t = running(pool, "att-parse").await;
    let user = id(5);
    let p = |q: &str| format!("/attendancesWithScheduleInfo/{user}{q}");
    let r = get(&t, &t.normal, &p("?fromdate=14-12-2026")).await;
    assert_eq!(
        (r.status, r.body.as_str()),
        (400, "Text '14-12-2026' could not be parsed at index 0")
    );
    assert!(r.content_type.unwrap().starts_with("text/plain"));
    assert_eq!(get(&t, &t.normal, &p("?office=zz")).await.status, 400);
    // the three at once: fromdate speaks
    let r = get(
        &t,
        &t.normal,
        "/attendancesWithScheduleInfo/zz?office=zz&fromdate=x",
    )
    .await;
    assert!(r.body.starts_with("Text 'x'"), "{}", r.body);
    let r = get(&t, &t.normal, "/attendancesWithScheduleInfo/zz?office=yy").await;
    assert_ne!(r.body, "Invalid UUID", "UUID.fromString, not toUUIDOrNull");
    assert_eq!(r.status, 400);
    let r = get(&t, &t.normal, "/attendancesWithScheduleInfo/zz").await;
    assert_eq!(r.status, 400);
    // the lenient parse of Java: `1-1-1-1-1` is a uuid
    let r = get(&t, &t.normal, "/attendancesWithScheduleInfo/1-1-1-1-1").await;
    assert_eq!((r.status, r.body.as_str()), (200, "[]"));
    for path in [
        "/externalAttendancesWithScheduleInfo",
        "/schedulesWithAttendanceInfo",
    ] {
        let r = get(&t, &t.normal, &format!("{path}?fromdate=x")).await;
        assert_eq!(r.status, 400, "{path}");
        assert_eq!(
            get(&t, &t.normal, &format!("{path}?office=zz"))
                .await
                .status,
            400,
            "{path}"
        );
    }
}

#[sqlx::test(migrations = false)]
async fn the_guest_view_filters_orders_and_hides_deleted_guest_rows(pool: PgPool) {
    let t = running(pool, "att-ext").await;
    let (o1, o2, m1) = base(&t.pool).await;
    let p = id(5);
    seed_person(&t.pool, p).await;
    let (a, b, c) = (
        lunch(&t.pool, 1, o1, m1, day(1), p).await,
        lunch(&t.pool, 2, o2, m1, day(-2), p).await,
        lunch(&t.pool, 3, o1, m1, day(6), p).await,
    );
    sqlx::query("UPDATE external_attendances SET is_deleted = true WHERE uuid = $1")
        .bind(guest(c))
        .execute(&t.pool)
        .await
        .unwrap();
    // a deleted lunch still shows its (live) guest row: the lunch's own flag is not a filter
    sqlx::query("UPDATE schedules SET is_deleted = true WHERE uuid = $1")
        .bind(b)
        .execute(&t.pool)
        .await
        .unwrap();
    let uuids = |r: &HttpAnswer| -> Vec<Value> {
        json_of(r)
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e["uuid"].clone())
            .collect()
    };
    let all = get(&t, &t.normal, "/externalAttendancesWithScheduleInfo").await;
    assert_eq!(uuids(&all), [json!(guest(a)), json!(guest(b))]);
    assert_eq!(
        first_keys(&all.body),
        [
            "uuid",
            "scheduleUuid",
            "menu",
            "date",
            "office",
            "attendancesCount"
        ]
    );
    let one = &json_of(&all)[0];
    assert_eq!(
        (one["attendancesCount"].clone(), one["office"].clone()),
        (json!(2), json!("O1"))
    );
    let from = get(
        &t,
        &t.normal,
        &format!("/externalAttendancesWithScheduleInfo?fromdate={}", day(1)),
    )
    .await;
    assert_eq!(uuids(&from), [json!(guest(a))]);
    let off = get(
        &t,
        &t.normal,
        &format!("/externalAttendancesWithScheduleInfo?office={o2}"),
    )
    .await;
    assert_eq!(uuids(&off), [json!(guest(b))]);
}

#[sqlx::test(migrations = false)]
async fn who_is_joining_lists_the_yes_answers_by_name_deleted_users_and_duplicates_included(
    pool: PgPool,
) {
    let t = running(pool, "att-who").await;
    let (o1, o2, m1) = base(&t.pool).await;
    let (zed, amy, bob, nay) = (id(10), id(11), id(12), id(13));
    for (u, name) in [(zed, "Zed"), (amy, "Amy"), (bob, "Bob"), (nay, "Nay")] {
        seed_person(&t.pool, u).await;
        sqlx::query("UPDATE users SET name = $1 WHERE uuid = $2")
            .bind(name)
            .bind(u)
            .execute(&t.pool)
            .await
            .unwrap();
    }
    let l = lunch(&t.pool, 1, o1, m1, day(2), zed).await; // zed: yes
    let add = |user: Uuid, n: u128, yes: Option<bool>, deleted: bool| {
        let pool = t.pool.clone();
        async move {
            sqlx::query("INSERT INTO attendances (uuid, schedule_uuid, user_uuid, is_attending, is_deleted) VALUES ($1, $2, $3, $4, $5)")
                .bind(id(500 + n)).bind(l).bind(user).bind(yes).bind(deleted).execute(&pool).await.unwrap();
        }
    };
    add(amy, 1, Some(true), false).await;
    add(bob, 2, Some(true), true).await; // a deleted attendance
    add(nay, 3, Some(false), false).await; // no
    add(zed, 4, Some(true), false).await; // a second yes of zed
    // a user who is deleted, inactive, with an office and opted out: listed, with the real flags
    sqlx::query("UPDATE users SET is_deleted = true, is_inactive = true, office_uuid = $1, opt_out_lunches = true WHERE uuid = $2")
        .bind(o2).bind(amy).execute(&t.pool).await.unwrap();
    // a lunch nobody answered, and a deleted lunch (not listed at all)
    let empty_lunch = lunch(&t.pool, 2, o1, m1, day(1), nay).await;
    sqlx::query("UPDATE attendances SET is_attending = NULL WHERE schedule_uuid = $1")
        .bind(empty_lunch)
        .execute(&t.pool)
        .await
        .unwrap();
    let hidden = lunch(&t.pool, 3, o1, m1, day(3), zed).await;
    sqlx::query("UPDATE schedules SET is_deleted = true WHERE uuid = $1")
        .bind(hidden)
        .execute(&t.pool)
        .await
        .unwrap();
    let r = get(&t, &t.normal, "/schedulesWithAttendanceInfo").await;
    let list = json_of(&r);
    let lunches = list.as_array().unwrap();
    assert_eq!(lunches.len(), 2, "the deleted lunch is not listed");
    // newest first: the lunch of day 2, then the empty one of day 1
    let who: Vec<&str> = lunches[0]["attendants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["name"].as_str().unwrap())
        .collect();
    assert_eq!(who, ["Amy", "Zed", "Zed"]);
    assert_eq!(
        lunches[0]["attendants"][0],
        json!({"uuid": amy, "name": "Amy", "emailAddress": format!("{amy}@x.y"), "officeUuid": null, "optOutLunches": false, "isInactive": true, "isDeleted": true})
    );
    assert_eq!(lunches[1]["attendants"], json!([]));
    assert_eq!(
        first_keys(&r.body),
        ["uuid", "menuName", "attendants", "date", "office"]
    );
    assert_eq!(
        (lunches[0]["menuName"].clone(), lunches[0]["office"].clone()),
        (json!("m"), json!("O1"))
    );
    // filters
    let q = get(
        &t,
        &t.normal,
        &format!("/schedulesWithAttendanceInfo?fromdate={}", day(2)),
    )
    .await;
    assert_eq!(json_of(&q).as_array().unwrap().len(), 1);
    let q = get(
        &t,
        &t.normal,
        &format!("/schedulesWithAttendanceInfo?office={o2}"),
    )
    .await;
    assert_eq!(q.body, "[]");
}

#[sqlx::test(migrations = false)]
async fn anonymous_calls_are_401_and_wrong_methods_405(pool: PgPool) {
    let t = running(pool, "att-auth").await;
    let some = id(1);
    for (m, p) in [
        ("POST", "/attendances".to_owned()),
        ("PUT", format!("/attendances/{some}")),
        ("PUT", format!("/externalAttendances/{some}")),
        ("GET", format!("/attendancesWithScheduleInfo/{some}")),
        ("GET", "/externalAttendancesWithScheduleInfo".to_owned()),
        ("GET", "/schedulesWithAttendanceInfo".to_owned()),
    ] {
        let r = http_call(&t.addr, m, &p, None, JSON, b"{}").await;
        assert_eq!(
            (r.status, r.body.as_str()),
            (401, "Token is not valid or has expired"),
            "{m} {p}"
        );
    }
    for (m, p) in [
        ("GET", "/attendances".to_owned()),
        ("DELETE", format!("/attendances/{some}")),
        ("GET", format!("/externalAttendances/{some}")),
        ("POST", "/schedulesWithAttendanceInfo".to_owned()),
    ] {
        let r = http_call(&t.addr, m, &p, Some(&t.admin), JSON, b"{}").await;
        assert_eq!(r.status, 405, "{m} {p}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_database_failure_is_400_text_on_the_writes_and_500_text_on_the_views(pool: PgPool) {
    let t = running(pool, "att-dbfail").await;
    let (o1, _, m1) = base(&t.pool).await;
    let (normal, _) = login(&t).await;
    let l = lunch(&t.pool, 1, o1, m1, day(1), normal).await;
    // authentication reads `users`, so only the attendance tables are taken away
    sqlx::query("ALTER TABLE attendances RENAME TO attendances_x")
        .execute(&t.pool)
        .await
        .unwrap();
    sqlx::query("ALTER TABLE external_attendances RENAME TO external_attendances_x")
        .execute(&t.pool)
        .await
        .unwrap();
    let text = |a: &HttpAnswer, status: u16, what: &str| {
        assert_eq!(a.status, status, "{what}");
        assert!(
            a.content_type.as_deref().unwrap().starts_with("text/plain"),
            "{what}"
        );
        assert!(!a.body.is_empty(), "{what}");
    };
    let body = json!({"scheduleUuid": l, "userUuid": normal, "isAttending": true});
    text(
        &call(&t, "POST", &t.normal, "/attendances", &body).await,
        400,
        "POST",
    );
    text(
        &call(
            &t,
            "PUT",
            &t.normal,
            &format!("/attendances/{}", att(l)),
            &json!({"isAttending": true}),
        )
        .await,
        400,
        "PUT",
    );
    text(
        &call(
            &t,
            "PUT",
            &t.normal,
            &format!("/externalAttendances/{}", guest(l)),
            &json!({"attendancesCount": 1}),
        )
        .await,
        400,
        "PUT guest",
    );
    for p in [
        format!("/attendancesWithScheduleInfo/{normal}"),
        "/externalAttendancesWithScheduleInfo".to_owned(),
        "/schedulesWithAttendanceInfo".to_owned(),
    ] {
        text(&get(&t, &t.normal, &p).await, 500, &p);
    }
}

#[sqlx::test(migrations = false)]
async fn a_write_that_changes_no_row_is_a_500_empty(pool: PgPool) {
    let t = running(pool, "att-zero").await;
    let (o1, _, m1) = base(&t.pool).await;
    let (normal, _) = login(&t).await;
    let l = lunch(&t.pool, 1, o1, m1, day(1), normal).await;
    sqlx::query("CREATE FUNCTION skip_row() RETURNS trigger AS $$ BEGIN RETURN NULL; END $$ LANGUAGE plpgsql")
        .execute(&t.pool).await.unwrap();
    for table in ["attendances", "external_attendances"] {
        let sql = format!(
            "CREATE TRIGGER skip_row BEFORE INSERT OR UPDATE ON {table} FOR EACH ROW EXECUTE FUNCTION skip_row()"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&t.pool)
            .await
            .unwrap();
    }
    let body = json!({"scheduleUuid": l, "userUuid": normal, "isAttending": true});
    for (method, path, body) in [
        ("POST", "/attendances".to_owned(), body),
        (
            "PUT",
            format!("/attendances/{}", att(l)),
            json!({"isAttending": false}),
        ),
        (
            "PUT",
            format!("/externalAttendances/{}", guest(l)),
            json!({"attendancesCount": 4}),
        ),
    ] {
        let r = call(&t, method, &t.normal, &path, &body).await;
        assert_eq!((r.status, r.body.as_str()), (500, ""), "{method} {path}");
        assert_eq!(r.content_type, None);
    }
}

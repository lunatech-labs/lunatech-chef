//! U-04: what the golden does not cover, through the real app: the enrolment of `POST /schedules`
//! and its three unprotected writes (D-1-13), the delete as one transaction, the filters of the
//! "with menus" views, deleted rows found by id, the order of the checks, database failures.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use chrono::{Duration, NaiveDate};
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

const JSON: Option<&str> = Some("application/json");

fn id(n: u128) -> Uuid {
    uuid_in(0x5000, n)
}

async fn get(t: &Running, token: &str, path: &str) -> HttpAnswer {
    http_call(&t.addr, "GET", path, Some(token), None, b"").await
}

async fn send(t: &Running, method: &str, path: &str, body: &Value) -> HttpAnswer {
    http_call(
        &t.addr,
        method,
        path,
        Some(&t.admin),
        JSON,
        body.to_string().as_bytes(),
    )
    .await
}

fn lunch_body(menu: Uuid, office: Uuid, date: &str) -> Value {
    json!({"menuUuid": menu, "officeUuid": office, "date": date})
}

fn today() -> NaiveDate {
    capture_day()
}

fn day(offset: i64) -> String {
    (today() + Duration::days(offset)).to_string()
}

/// Two offices and two menus.
async fn base(pool: &PgPool) -> (Uuid, Uuid, Uuid, Uuid) {
    let (o1, o2, m1, m2) = (id(1), id(2), id(3), id(4));
    seed_office(pool, o1, "O1").await;
    seed_office(pool, o2, "O2").await;
    seed_menu(pool, m1).await;
    seed_menu(pool, m2).await;
    (o1, o2, m1, m2)
}

async fn count(pool: &PgPool, sql: &str) -> i64 {
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn refuse_writes_on(pool: &PgPool, table: &str, event: &str) {
    sqlx::query("CREATE FUNCTION refuse() RETURNS trigger AS $$ BEGIN RAISE EXCEPTION 'refused'; END $$ LANGUAGE plpgsql")
        .execute(pool).await.unwrap();
    let sql = format!(
        "CREATE TRIGGER refuse BEFORE {event} ON {table} FOR EACH ROW EXECUTE FUNCTION refuse()"
    );
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .execute(pool)
        .await
        .unwrap();
}

/// The keys of the first object of a JSON array, in the order written (a parsed `Value` sorts them).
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

fn array(a: &HttpAnswer) -> Vec<Value> {
    json_of(a).as_array().unwrap().clone()
}

#[sqlx::test(migrations = false)]
async fn a_new_lunch_enrols_every_live_user_and_gets_its_guest_row(pool: PgPool) {
    let t = running(pool, "sch-enrol").await;
    let (o1, _, m1, _) = base(&t.pool).await;
    // two users by their first login, and a deleted one
    for token in [&t.normal, &t.admin] {
        assert_eq!(get(&t, token, "/me").await.status, 200);
    }
    let gone = id(50);
    seed_person(&t.pool, gone).await;
    sqlx::query("UPDATE users SET is_deleted = true WHERE uuid = $1")
        .bind(gone)
        .execute(&t.pool)
        .await
        .unwrap();
    let r = send(&t, "POST", "/schedules", &lunch_body(m1, o1, &day(3))).await;
    assert_eq!((r.status, r.body.as_str()), (201, ""));
    assert_eq!(r.content_type, None);
    assert_eq!(count(&t.pool, "SELECT count(*) FROM schedules").await, 1);
    // one NULL, live attendance for each of the two live users; none for the deleted one
    let rows: Vec<(Uuid, Option<bool>, bool)> =
        sqlx::query_as("SELECT user_uuid, is_attending, is_deleted FROM attendances")
            .fetch_all(&t.pool)
            .await
            .unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|(u, a, d)| *u != gone && a.is_none() && !d));
    let guest: Vec<(i16, bool)> =
        sqlx::query_as("SELECT attendances_count, is_deleted FROM external_attendances")
            .fetch_all(&t.pool)
            .await
            .unwrap();
    assert_eq!(guest, [(0, false)]);
    // the lunch as the list shows it, and a second lunch enrols the same users again
    let l = &array(&get(&t, &t.normal, "/schedules").await)[0];
    let ymd = today() + Duration::days(3);
    assert_eq!(l["date"], json!([ymd.year(), ymd.month(), ymd.day()]));
    assert_eq!(l["isDeleted"], false);
    send(&t, "POST", "/schedules", &lunch_body(m1, o1, &day(3))).await;
    assert_eq!(count(&t.pool, "SELECT count(*) FROM attendances").await, 4);
    assert_eq!(
        count(&t.pool, "SELECT count(*) FROM external_attendances").await,
        2
    );
}

use chrono::Datelike;

#[sqlx::test(migrations = false)]
async fn with_no_user_the_lunch_is_still_created_with_its_guest_row(pool: PgPool) {
    let t = running(pool, "sch-nouser").await;
    let (o1, _, m1, _) = base(&t.pool).await;
    let r = send(&t, "POST", "/schedules", &lunch_body(m1, o1, &day(1))).await;
    assert_eq!(r.status, 201);
    assert_eq!(count(&t.pool, "SELECT count(*) FROM attendances").await, 0);
    assert_eq!(
        count(&t.pool, "SELECT count(*) FROM external_attendances").await,
        1
    );
}

#[sqlx::test(migrations = false)]
async fn an_unknown_office_or_menu_is_a_400_text_and_leaves_nothing(pool: PgPool) {
    let t = running(pool, "sch-fk").await;
    let (o1, _, m1, _) = base(&t.pool).await;
    for body in [
        lunch_body(m1, id(99), &day(1)),
        lunch_body(id(99), o1, &day(1)),
    ] {
        let r = send(&t, "POST", "/schedules", &body).await;
        assert_eq!(r.status, 400);
        assert!(r.content_type.unwrap().starts_with("text/plain"));
        assert!(!r.body.is_empty());
    }
    assert_eq!(count(&t.pool, "SELECT count(*) FROM schedules").await, 0);
    // a year beyond what the database column is given here: the failure of the insert
    let r = send(
        &t,
        "POST",
        "/schedules",
        &lunch_body(m1, o1, "+300000-01-01"),
    )
    .await;
    assert_eq!(r.status, 400);
    assert_eq!(count(&t.pool, "SELECT count(*) FROM schedules").await, 0);
}

#[sqlx::test(migrations = false)]
async fn a_failure_after_the_lunch_leaves_it_written_d_1_13(pool: PgPool) {
    let t = running(pool, "sch-half").await;
    let (o1, _, m1, _) = base(&t.pool).await;
    assert_eq!(get(&t, &t.normal, "/me").await.status, 200);
    refuse_writes_on(&t.pool, "attendances", "INSERT").await;
    let r = send(&t, "POST", "/schedules", &lunch_body(m1, o1, &day(1))).await;
    assert_eq!(
        r.status, 400,
        "the enrolment failed: the exception message as text"
    );
    assert!(r.content_type.unwrap().starts_with("text/plain"));
    assert_eq!(count(&t.pool, "SELECT count(*) FROM schedules").await, 1);
    assert_eq!(
        count(&t.pool, "SELECT count(*) FROM external_attendances").await,
        0
    );
}

#[sqlx::test(migrations = false)]
async fn a_failure_of_the_guest_row_leaves_the_lunch_and_its_attendances(pool: PgPool) {
    let t = running(pool, "sch-half2").await;
    let (o1, _, m1, _) = base(&t.pool).await;
    assert_eq!(get(&t, &t.normal, "/me").await.status, 200);
    refuse_writes_on(&t.pool, "external_attendances", "INSERT").await;
    let r = send(&t, "POST", "/schedules", &lunch_body(m1, o1, &day(1))).await;
    assert_eq!(r.status, 400);
    assert_eq!(count(&t.pool, "SELECT count(*) FROM schedules").await, 1);
    assert_eq!(count(&t.pool, "SELECT count(*) FROM attendances").await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_checks_come_in_the_routes_order(pool: PgPool) {
    let t = running(pool, "sch-order").await;
    let (o1, _, m1, _) = base(&t.pool).await;
    let some = id(77);
    // a non-admin is refused before the body is read, and before the uuid is looked at
    for (m, p) in [
        ("POST", "/schedules".to_owned()),
        ("PUT", format!("/schedules/{some}")),
        ("PUT", "/schedules/zz".to_owned()),
        ("DELETE", "/schedules/zz".to_owned()),
        ("POST", "/recurrentschedules".to_owned()),
        ("PUT", format!("/recurrentschedules/{some}")),
        ("DELETE", format!("/recurrentschedules/{some}")),
    ] {
        let r = http_call(&t.addr, m, &p, Some(&t.normal), JSON, b"not json").await;
        assert_eq!(
            (r.status, r.body.as_str()),
            (403, "Administrator rights required"),
            "{m} {p}"
        );
    }
    // an admin: the uuid (400 text) before the body, then the body (400 text)
    for p in ["/schedules/zz", "/recurrentschedules/zz"] {
        let r = http_call(&t.addr, "PUT", p, Some(&t.admin), JSON, b"not json").await;
        assert_eq!((r.status, r.body.as_str()), (400, "Invalid UUID"), "{p}");
        assert!(r.content_type.unwrap().starts_with("text/plain"));
        for m in ["GET", "DELETE"] {
            let r = http_call(&t.addr, m, p, Some(&t.admin), None, b"").await;
            assert_eq!(
                (r.status, r.body.as_str()),
                (400, "Invalid UUID"),
                "{m} {p}"
            );
        }
    }
    let r = http_call(
        &t.addr,
        "PUT",
        &format!("/schedules/{some}"),
        Some(&t.admin),
        JSON,
        b"not json",
    )
    .await;
    assert_eq!(r.status, 400);
    assert!(!r.body.is_empty());
    let r = send(
        &t,
        "POST",
        "/schedules",
        &json!({"menuUuid": m1, "officeUuid": o1}),
    )
    .await;
    assert_eq!(r.status, 400, "a missing date");
    // anonymous: 401 everywhere; a non-admin may read
    for p in [
        "/schedules",
        "/schedulesWithMenusInfo",
        "/recurrentschedules",
        "/recurrentSchedulesWithMenusInfo",
    ] {
        assert_eq!(
            http_call(&t.addr, "GET", p, None, None, b"").await.status,
            401,
            "{p}"
        );
        assert_eq!(get(&t, &t.normal, p).await.status, 200, "{p}");
    }
    // wrong methods
    for p in [
        "/schedules",
        "/recurrentschedules",
        "/schedulesWithMenusInfo",
    ] {
        let r = http_call(&t.addr, "PATCH", p, Some(&t.admin), JSON, b"{}").await;
        assert_eq!(r.status, 405, "{p}");
    }
}

#[sqlx::test(migrations = false)]
async fn the_update_sets_three_columns_and_touches_nothing_else(pool: PgPool) {
    let t = running(pool, "sch-put").await;
    let (o1, o2, m1, m2) = base(&t.pool).await;
    let lunch = id(100);
    let p = id(5);
    seed_person(&t.pool, p).await;
    seed_lunch(
        &t.pool,
        lunch,
        o1,
        m1,
        today() + Duration::days(1),
        false,
        p,
    )
    .await;
    let r = send(
        &t,
        "PUT",
        &format!("/schedules/{lunch}"),
        &lunch_body(m2, o2, &day(40)),
    )
    .await;
    assert_eq!((r.status, r.body.as_str()), (200, ""));
    let one = json_of(&get(&t, &t.admin, &format!("/schedules/{lunch}")).await);
    assert_eq!(one["menuUuid"], json!(m2));
    assert_eq!(one["officeUuid"], json!(o2));
    // no cascade: the attendance and the guest row are as they were
    assert_eq!(lunch_flags(&t.pool, lunch).await, (false, false, false));
    // an unknown id: 500 empty; a deleted lunch can still be updated (no filter)
    let r = send(
        &t,
        "PUT",
        &format!("/schedules/{}", id(98)),
        &lunch_body(m1, o1, &day(1)),
    )
    .await;
    assert_eq!((r.status, r.body.as_str()), (500, ""));
    sqlx::query("UPDATE schedules SET is_deleted = true WHERE uuid = $1")
        .bind(lunch)
        .execute(&t.pool)
        .await
        .unwrap();
    let r = send(
        &t,
        "PUT",
        &format!("/schedules/{lunch}"),
        &lunch_body(m1, o1, &day(2)),
    )
    .await;
    assert_eq!(r.status, 200);
    // an unknown office is the foreign key: 400 text
    let r = send(
        &t,
        "PUT",
        &format!("/schedules/{lunch}"),
        &lunch_body(m1, id(99), &day(2)),
    )
    .await;
    assert_eq!(r.status, 400);
}

#[sqlx::test(migrations = false)]
async fn the_delete_cancels_the_lunch_its_attendances_and_its_guests_in_one_transaction(
    pool: PgPool,
) {
    let t = running(pool, "sch-del").await;
    let (o1, _, m1, _) = base(&t.pool).await;
    let p = id(5);
    seed_person(&t.pool, p).await;
    let (a, b) = (id(100), id(200));
    seed_lunch(&t.pool, a, o1, m1, today() - Duration::days(5), false, p).await;
    seed_lunch(&t.pool, b, o1, m1, today() + Duration::days(5), false, p).await;
    // a refused guest update rolls the whole delete back
    refuse_writes_on(&t.pool, "external_attendances", "UPDATE").await;
    let r = http_call(
        &t.addr,
        "DELETE",
        &format!("/schedules/{a}"),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    assert_eq!(r.status, 500);
    assert_eq!(lunch_flags(&t.pool, a).await, (false, false, false));
    sqlx::query("DROP TRIGGER refuse ON external_attendances")
        .execute(&t.pool)
        .await
        .unwrap();
    // a past lunch is deleted too (no date rule here), only the one named
    let del = |id: Uuid| {
        let t = &t;
        async move {
            http_call(
                &t.addr,
                "DELETE",
                &format!("/schedules/{id}"),
                Some(&t.admin),
                None,
                b"",
            )
            .await
        }
    };
    let r = del(a).await;
    assert_eq!((r.status, r.body.as_str()), (200, ""));
    assert_eq!(lunch_flags(&t.pool, a).await, (true, true, true));
    assert_eq!(lunch_flags(&t.pool, b).await, (false, false, false));
    // again: the update still matches the row; unknown: 500 empty
    assert_eq!(del(a).await.status, 200);
    let r = del(id(98)).await;
    assert_eq!((r.status, r.body.as_str()), (500, ""));
    // the list hides it, the id still finds it (R-1-15)
    let ids: Vec<Value> = array(&get(&t, &t.admin, "/schedules").await)
        .iter()
        .map(|l| l["uuid"].clone())
        .collect();
    assert_eq!(ids, [json!(b)]);
    let one = get(&t, &t.admin, &format!("/schedules/{a}")).await;
    assert_eq!(json_of(&one)["isDeleted"], true);
    assert_eq!(
        get(&t, &t.admin, &format!("/schedules/{}", id(97)))
            .await
            .status,
        404
    );
}

#[sqlx::test(migrations = false)]
async fn the_list_is_by_date_ascending_the_views_descending(pool: PgPool) {
    let t = running(pool, "sch-order2").await;
    let (o1, _, m1, _) = base(&t.pool).await;
    let p = id(5);
    seed_person(&t.pool, p).await;
    for (n, off) in [(1u128, 5i64), (2, -3), (3, 9)] {
        seed_lunch(
            &t.pool,
            id(n * 100),
            o1,
            m1,
            today() + Duration::days(off),
            false,
            p,
        )
        .await;
    }
    let order =
        |a: &HttpAnswer| -> Vec<Value> { array(a).iter().map(|l| l["uuid"].clone()).collect() };
    let list = order(&get(&t, &t.admin, "/schedules").await);
    assert_eq!(list, [json!(id(200)), json!(id(100)), json!(id(300))]);
    let view = order(&get(&t, &t.normal, "/schedulesWithMenusInfo").await);
    assert_eq!(view, [json!(id(300)), json!(id(100)), json!(id(200))]);
}

#[sqlx::test(migrations = false)]
async fn the_views_filter_by_date_and_office_and_find_deleted_menus_and_offices(pool: PgPool) {
    let t = running(pool, "sch-views").await;
    let (o1, o2, m1, _) = base(&t.pool).await;
    let p = id(5);
    seed_person(&t.pool, p).await;
    seed_lunch(&t.pool, id(100), o1, m1, today(), false, p).await;
    seed_lunch(
        &t.pool,
        id(200),
        o2,
        m1,
        today() + Duration::days(1),
        false,
        p,
    )
    .await;
    seed_lunch(
        &t.pool,
        id(300),
        o1,
        m1,
        today() - Duration::days(1),
        false,
        p,
    )
    .await;
    seed_lunch(
        &t.pool,
        id(400),
        o1,
        m1,
        today() + Duration::days(2),
        true,
        p,
    )
    .await;
    let uuids =
        |a: &HttpAnswer| -> Vec<Value> { array(a).iter().map(|l| l["uuid"].clone()).collect() };
    let q = |s: &str| format!("/schedulesWithMenusInfo{s}");
    // neither: all but the deleted one
    assert_eq!(uuids(&get(&t, &t.normal, &q("")).await).len(), 3);
    // fromdate alone, inclusive of the day itself
    let from = format!("?fromdate={}", day(0));
    assert_eq!(
        uuids(&get(&t, &t.normal, &q(&from)).await),
        [json!(id(200)), json!(id(100))]
    );
    // office alone
    let off = format!("?office={o2}");
    assert_eq!(uuids(&get(&t, &t.normal, &q(&off)).await), [json!(id(200))]);
    // both
    let both = format!("?fromdate={}&office={o1}", day(0));
    assert_eq!(
        uuids(&get(&t, &t.normal, &q(&both)).await),
        [json!(id(100))]
    );
    // the query names ignore ASCII case (step 148), a repeated one counts its first value (step
    // 151), an unknown one is ignored
    assert_eq!(
        uuids(&get(&t, &t.normal, &q(&format!("?FROMDATE={}", day(0)))).await).len(),
        2
    );
    let twice = format!("?fromdate={}&fromdate={}", day(0), day(-30));
    assert_eq!(uuids(&get(&t, &t.normal, &q(&twice)).await).len(), 2);
    assert_eq!(uuids(&get(&t, &t.normal, &q("?zzz=1")).await).len(), 3);
    // the shape of one entry: uuid, menu (uuid, name, dishes), date, office (uuid, city, country, isDeleted)
    let first = &array(&get(&t, &t.normal, &q(&off)).await)[0];
    assert_eq!(
        first,
        &json!({"uuid": id(200), "menu": {"uuid": m1, "name": "m", "dishes": []},
                "date": [(today()+Duration::days(1)).year(), (today()+Duration::days(1)).month(), (today()+Duration::days(1)).day()],
                "office": {"uuid": o2, "city": "O2", "country": "NL", "isDeleted": false}})
    );
    // a deleted menu and a deleted office are still joined in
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
    let one = json_of(
        &get(
            &t,
            &t.normal,
            &format!("/schedulesWithMenusInfo/{}", id(200)),
        )
        .await,
    );
    assert_eq!(one["office"]["isDeleted"], true);
    // a deleted lunch is found by id; an unknown one is a 404; a bad one is 400 text
    assert_eq!(
        get(
            &t,
            &t.normal,
            &format!("/schedulesWithMenusInfo/{}", id(400))
        )
        .await
        .status,
        200
    );
    let r = get(
        &t,
        &t.normal,
        &format!("/schedulesWithMenusInfo/{}", id(96)),
    )
    .await;
    assert_eq!((r.status, r.body.as_str()), (404, ""));
    let r = get(&t, &t.normal, "/schedulesWithMenusInfo/zz").await;
    assert_eq!(r.status, 400);
    assert!(r.content_type.unwrap().starts_with("text/plain"));
}

#[sqlx::test(migrations = false)]
async fn the_view_filters_that_do_not_parse_are_400_text_fromdate_first(pool: PgPool) {
    let t = running(pool, "sch-bad").await;
    let r = get(&t, &t.normal, "/schedulesWithMenusInfo?fromdate=14-12-2026").await;
    assert_eq!(
        (r.status, r.body.as_str()),
        (400, "Text '14-12-2026' could not be parsed at index 0")
    );
    assert!(r.content_type.unwrap().starts_with("text/plain"));
    let r = get(&t, &t.normal, "/schedulesWithMenusInfo?office=zz").await;
    assert_eq!(r.status, 400);
    let both = get(
        &t,
        &t.normal,
        "/schedulesWithMenusInfo?office=zz&fromdate=x",
    )
    .await;
    assert!(both.body.starts_with("Text 'x'"), "{}", both.body);
    for q in ["fromdate=", "fromdate"] {
        let r = get(&t, &t.normal, &format!("/schedulesWithMenusInfo?{q}")).await;
        assert_eq!(r.status, 400, "{q}");
    }
    let r = get(&t, &t.normal, "/recurrentSchedulesWithMenusInfo?office=zz").await;
    assert_eq!(r.status, 400);
    // `UUID.fromString` is lenient (`1-1-1-1-1` is a uuid): found nothing, not a 400
    for path in [
        "/schedulesWithMenusInfo/1-1-1-1-1",
        "/recurrentSchedulesWithMenusInfo/1-1-1-1-1",
    ] {
        assert_eq!(get(&t, &t.normal, path).await.status, 404, "{path}");
    }
    for path in [
        "/schedulesWithMenusInfo?office=1-1-1-1-1",
        "/recurrentSchedulesWithMenusInfo?office=1-1-1-1-1",
    ] {
        let r = get(&t, &t.normal, path).await;
        assert_eq!((r.status, r.body.as_str()), (200, "[]"), "{path}");
    }
}

#[sqlx::test(migrations = false)]
async fn recurrent_rules_are_made_changed_and_deleted_without_side_effects(pool: PgPool) {
    let t = running(pool, "sch-rec").await;
    let (o1, o2, m1, m2) = base(&t.pool).await;
    let body = |m: Uuid, o: Uuid, days: i64, next: &str| json!({"menuUuid": m, "officeUuid": o, "repetitionDays": days, "nextDate": next});
    assert_eq!(get(&t, &t.normal, "/me").await.status, 200);
    let r = send(&t, "POST", "/recurrentschedules", &body(m1, o1, 7, &day(4))).await;
    assert_eq!((r.status, r.body.as_str()), (201, ""));
    // no enrolment, no lunch, no guest row; zero and negative intervals are accepted
    assert_eq!(count(&t.pool, "SELECT count(*) FROM attendances").await, 0);
    assert_eq!(count(&t.pool, "SELECT count(*) FROM schedules").await, 0);
    assert_eq!(
        send(&t, "POST", "/recurrentschedules", &body(m2, o2, 0, &day(5)))
            .await
            .status,
        201
    );
    assert_eq!(
        send(
            &t,
            "POST",
            "/recurrentschedules",
            &body(m2, o2, -3, &day(6))
        )
        .await
        .status,
        201
    );
    let all = array(&get(&t, &t.normal, "/recurrentschedules").await);
    assert_eq!(all.len(), 3);
    let mut days: Vec<i64> = all
        .iter()
        .map(|r| r["repetitionDays"].as_i64().unwrap())
        .collect();
    days.sort_unstable();
    assert_eq!(days, [-3, 0, 7]);
    let rule = all
        .iter()
        .find(|r| r["repetitionDays"] == 7)
        .unwrap()
        .clone();
    let rid = rule["uuid"].as_str().unwrap().to_owned();
    assert_eq!(rule["isDeleted"], false);
    let raw = get(&t, &t.normal, "/recurrentschedules").await;
    assert_eq!(
        first_keys(&raw.body),
        [
            "uuid",
            "menuUuid",
            "officeUuid",
            "repetitionDays",
            "nextDate",
            "isDeleted"
        ]
    );
    // the update sets the four columns
    let r = send(
        &t,
        "PUT",
        &format!("/recurrentschedules/{rid}"),
        &body(m2, o2, 21, &day(20)),
    )
    .await;
    assert_eq!((r.status, r.body.as_str()), (200, ""));
    let one = json_of(&get(&t, &t.normal, &format!("/recurrentschedules/{rid}")).await);
    assert_eq!(
        (one["repetitionDays"].clone(), one["officeUuid"].clone()),
        (json!(21), json!(o2))
    );
    // the view: office filter, the full menu and office, the order the database gives
    let view = array(
        &get(
            &t,
            &t.normal,
            &format!("/recurrentSchedulesWithMenusInfo?office={o1}"),
        )
        .await,
    );
    assert!(view.is_empty());
    let view = array(
        &get(
            &t,
            &t.normal,
            &format!("/recurrentSchedulesWithMenusInfo?office={o2}"),
        )
        .await,
    );
    assert_eq!(view.len(), 3);
    let raw = get(
        &t,
        &t.normal,
        &format!("/recurrentSchedulesWithMenusInfo?office={o2}"),
    )
    .await;
    assert_eq!(
        first_keys(&raw.body),
        ["uuid", "menu", "nextDate", "office", "repetitionDays"]
    );
    let one = json_of(
        &get(
            &t,
            &t.normal,
            &format!("/recurrentSchedulesWithMenusInfo/{rid}"),
        )
        .await,
    );
    assert_eq!(one["office"]["city"], "O2");
    // the delete only flags the rule (the list hides it, the id finds it); unknown ids are 500 / 404
    let r = http_call(
        &t.addr,
        "DELETE",
        &format!("/recurrentschedules/{rid}"),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    assert_eq!((r.status, r.body.as_str()), (200, ""));
    assert_eq!(
        array(&get(&t, &t.normal, "/recurrentschedules").await).len(),
        2
    );
    assert_eq!(
        json_of(&get(&t, &t.normal, &format!("/recurrentschedules/{rid}")).await)["isDeleted"],
        true
    );
    assert_eq!(
        get(
            &t,
            &t.normal,
            &format!("/recurrentSchedulesWithMenusInfo/{rid}")
        )
        .await
        .status,
        200
    );
    let ghost = id(97);
    let r = http_call(
        &t.addr,
        "DELETE",
        &format!("/recurrentschedules/{ghost}"),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    assert_eq!(r.status, 500);
    let r = send(
        &t,
        "PUT",
        &format!("/recurrentschedules/{ghost}"),
        &body(m1, o1, 7, &day(1)),
    )
    .await;
    assert_eq!(r.status, 500);
    assert_eq!(
        get(&t, &t.normal, &format!("/recurrentschedules/{ghost}"))
            .await
            .status,
        404
    );
    assert_eq!(
        get(
            &t,
            &t.normal,
            &format!("/recurrentSchedulesWithMenusInfo/{ghost}")
        )
        .await
        .status,
        404
    );
    // an unknown office or menu is the foreign key; an interval that is not a number is a body error
    assert_eq!(
        send(
            &t,
            "POST",
            "/recurrentschedules",
            &body(m1, id(99), 7, &day(4))
        )
        .await
        .status,
        400
    );
    let r = send(
        &t,
        "POST",
        "/recurrentschedules",
        &json!({"menuUuid": m1, "officeUuid": o1, "repetitionDays": "x", "nextDate": day(4)}),
    )
    .await;
    assert_eq!(r.status, 400);
}

#[sqlx::test(migrations = false)]
async fn a_database_failure_is_400_text_on_post_and_put_and_500_text_elsewhere(pool: PgPool) {
    let t = running(pool, "sch-dbfail").await;
    let (o1, _, m1, _) = base(&t.pool).await;
    let lunch = id(100);
    let p = id(5);
    seed_person(&t.pool, p).await;
    seed_lunch(&t.pool, lunch, o1, m1, today(), false, p).await;
    // authentication reads `users`, so only the lunch tables are taken away
    sqlx::query("ALTER TABLE schedules RENAME TO schedules_x")
        .execute(&t.pool)
        .await
        .unwrap();
    sqlx::query("ALTER TABLE recurrent_schedules RENAME TO recurrent_schedules_x")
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
    text(
        &send(&t, "POST", "/schedules", &lunch_body(m1, o1, &day(1))).await,
        400,
        "POST",
    );
    text(
        &send(
            &t,
            "PUT",
            &format!("/schedules/{lunch}"),
            &lunch_body(m1, o1, &day(1)),
        )
        .await,
        400,
        "PUT",
    );
    let r = http_call(
        &t.addr,
        "DELETE",
        &format!("/schedules/{lunch}"),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    text(&r, 500, "DELETE");
    for p in [
        "/schedules".to_owned(),
        format!("/schedules/{lunch}"),
        "/schedulesWithMenusInfo".to_owned(),
        format!("/schedulesWithMenusInfo/{lunch}"),
        "/recurrentschedules".to_owned(),
        format!("/recurrentschedules/{lunch}"),
        "/recurrentSchedulesWithMenusInfo".to_owned(),
        format!("/recurrentSchedulesWithMenusInfo/{lunch}"),
    ] {
        text(&get(&t, &t.admin, &p).await, 500, &p);
    }
    let body = json!({"menuUuid": m1, "officeUuid": o1, "repetitionDays": 7, "nextDate": day(4)});
    text(
        &send(&t, "POST", "/recurrentschedules", &body).await,
        400,
        "POST rule",
    );
    text(
        &send(&t, "PUT", &format!("/recurrentschedules/{lunch}"), &body).await,
        400,
        "PUT rule",
    );
    let r = http_call(
        &t.addr,
        "DELETE",
        &format!("/recurrentschedules/{lunch}"),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    text(&r, 500, "DELETE rule");
}

#[sqlx::test(migrations = false)]
async fn the_enrolment_is_one_statement_per_user_so_a_failure_leaves_the_earlier_rows(
    pool: PgPool,
) {
    let t = running(pool, "sch-loop").await;
    let (o1, _, m1, _) = base(&t.pool).await;
    for token in [&t.normal, &t.admin] {
        assert_eq!(get(&t, token, "/me").await.status, 200);
    }
    // the second insert into `attendances` of the request is refused
    sqlx::query("CREATE FUNCTION refuse_second() RETURNS trigger AS $$ BEGIN IF (SELECT count(*) FROM attendances) >= 1 THEN RAISE EXCEPTION 'refused'; END IF; RETURN NEW; END $$ LANGUAGE plpgsql")
        .execute(&t.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER refuse_second BEFORE INSERT ON attendances FOR EACH ROW EXECUTE FUNCTION refuse_second()")
        .execute(&t.pool).await.unwrap();
    let r = send(&t, "POST", "/schedules", &lunch_body(m1, o1, &day(1))).await;
    assert_eq!(r.status, 400);
    assert_eq!(
        count(&t.pool, "SELECT count(*) FROM attendances").await,
        1,
        "the first user's row stays (D-1-13)"
    );
    assert_eq!(count(&t.pool, "SELECT count(*) FROM schedules").await, 1);
}

#[sqlx::test(migrations = false)]
async fn an_insert_that_writes_no_row_is_a_500_empty_and_stops_the_enrolment(pool: PgPool) {
    let t = running(pool, "sch-zero").await;
    let (o1, _, m1, _) = base(&t.pool).await;
    assert_eq!(get(&t, &t.normal, "/me").await.status, 200);
    sqlx::query("CREATE FUNCTION skip_row() RETURNS trigger AS $$ BEGIN RETURN NULL; END $$ LANGUAGE plpgsql")
        .execute(&t.pool).await.unwrap();
    // the lunch itself is skipped: 0 rows, so no enrolment and no guest row, and a 500 with no body
    sqlx::query("CREATE TRIGGER skip_row BEFORE INSERT ON schedules FOR EACH ROW EXECUTE FUNCTION skip_row()")
        .execute(&t.pool).await.unwrap();
    let r = send(&t, "POST", "/schedules", &lunch_body(m1, o1, &day(1))).await;
    assert_eq!((r.status, r.body.as_str()), (500, ""));
    assert_eq!(r.content_type, None);
    sqlx::query("DROP TRIGGER skip_row ON schedules")
        .execute(&t.pool)
        .await
        .unwrap();
    // the guest row is skipped: the lunch and the attendance stay, the answer is the same 500
    sqlx::query("CREATE TRIGGER skip_row BEFORE INSERT ON external_attendances FOR EACH ROW EXECUTE FUNCTION skip_row()")
        .execute(&t.pool).await.unwrap();
    let r = send(&t, "POST", "/schedules", &lunch_body(m1, o1, &day(1))).await;
    assert_eq!((r.status, r.body.as_str()), (500, ""));
    assert_eq!(count(&t.pool, "SELECT count(*) FROM schedules").await, 1);
    assert_eq!(count(&t.pool, "SELECT count(*) FROM attendances").await, 1);
    // a rule whose insert writes no row is a 500 too
    sqlx::query("CREATE TRIGGER skip_row BEFORE INSERT ON recurrent_schedules FOR EACH ROW EXECUTE FUNCTION skip_row()")
        .execute(&t.pool).await.unwrap();
    let rule = json!({"menuUuid": m1, "officeUuid": o1, "repetitionDays": 7, "nextDate": day(4)});
    let r = send(&t, "POST", "/recurrentschedules", &rule).await;
    assert_eq!((r.status, r.body.as_str()), (500, ""));
}

#[sqlx::test(migrations = false)]
async fn a_rule_update_keeps_zero_and_negative_intervals_and_the_lists_keep_their_key_order(
    pool: PgPool,
) {
    let t = running(pool, "sch-days").await;
    let (o1, _, m1, _) = base(&t.pool).await;
    let body = |days: i64| json!({"menuUuid": m1, "officeUuid": o1, "repetitionDays": days, "nextDate": day(4)});
    assert_eq!(
        send(&t, "POST", "/recurrentschedules", &body(7))
            .await
            .status,
        201
    );
    let rid = array(&get(&t, &t.admin, "/recurrentschedules").await)[0]["uuid"]
        .as_str()
        .unwrap()
        .to_owned();
    for days in [0, -3, 365] {
        let r = send(
            &t,
            "PUT",
            &format!("/recurrentschedules/{rid}"),
            &body(days),
        )
        .await;
        assert_eq!(r.status, 200);
        let one = json_of(&get(&t, &t.admin, &format!("/recurrentschedules/{rid}")).await);
        assert_eq!(one["repetitionDays"], json!(days));
    }
    // the key order of a lunch and of a lunch with its menu and office
    send(&t, "POST", "/schedules", &lunch_body(m1, o1, &day(1))).await;
    let raw = get(&t, &t.admin, "/schedules").await;
    assert_eq!(
        first_keys(&raw.body),
        ["uuid", "menuUuid", "date", "officeUuid", "isDeleted"]
    );
    let raw = get(&t, &t.normal, "/schedulesWithMenusInfo").await;
    assert_eq!(first_keys(&raw.body), ["uuid", "menu", "date", "office"]);
}

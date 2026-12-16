//! U-01: what the golden does not cover. The store operations and the shared cascade on seeded
//! data (lunches at D-1, D0, D+1 and D+3), and the routes through the real app: database failures,
//! wrong bodies, the query `uuid`, unknown and deleted offices, the wire shape.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use chef::domain::office::Office;
use chef::domain::requests::UpdatedOffice;
use chef::store::cascade::{Owner, cancel_lunches_after};
use chef::store::offices;
use chrono::{Duration, NaiveDate};
use common::*;
use parity::doubles::clock::SharedClock;
use sqlx::PgPool;
use uuid::Uuid;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(0x1000_0000_0000_4000_8000_0000_0000_0000 + n)
}

fn today() -> NaiveDate {
    capture_day()
}

fn day(offset: i64) -> NaiveDate {
    today() + Duration::days(offset)
}

async fn office_deleted(pool: &PgPool, uuid: Uuid) -> bool {
    sqlx::query_scalar("SELECT is_deleted FROM offices WHERE uuid = $1")
        .bind(uuid)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Two offices, two menus, one person; office A's lunches at D-1, D0, D+1 and D+3 with menu M1,
/// office B's lunch at D+1 with M1, and office A's lunch at D+1 with M2.
async fn seeded(pool: &PgPool) -> (Uuid, Uuid) {
    apply_legacy_schema(pool).await;
    let (a, b, m1, m2, u) = (id(1), id(2), id(3), id(4), id(5));
    seed_office(pool, a, "A").await;
    seed_office(pool, b, "B").await;
    seed_menu(pool, m1).await;
    seed_menu(pool, m2).await;
    seed_person(pool, u).await;
    for (n, d) in [(10u128, -1i64), (20, 0), (30, 1), (40, 3)] {
        seed_lunch(pool, id(n * 10), a, m1, day(d), false, u).await;
    }
    seed_lunch(pool, id(500), b, m1, day(1), false, u).await;
    seed_lunch(pool, id(600), a, m2, day(1), false, u).await;
    (a, b)
}

#[sqlx::test(migrations = false)]
async fn the_delete_cancels_the_lunches_strictly_after_today_with_their_attendances(pool: PgPool) {
    let (a, b) = seeded(&pool).await;
    assert_eq!(offices::delete(&pool, a, today()).await.unwrap(), 1);
    assert!(office_deleted(&pool, a).await);
    assert!(!office_deleted(&pool, b).await);
    // D-1 and D0 stay (R-1-13: "lunches today or earlier stay")
    assert_eq!(lunch_flags(&pool, id(100)).await, (false, false, false));
    assert_eq!(lunch_flags(&pool, id(200)).await, (false, false, false));
    // D+1 and D+3 are cancelled with their attendances and guest counts
    assert_eq!(lunch_flags(&pool, id(300)).await, (true, true, true));
    assert_eq!(lunch_flags(&pool, id(400)).await, (true, true, true));
    // the other menu's lunch of the same office goes too; another office's lunch stays
    assert_eq!(lunch_flags(&pool, id(600)).await, (true, true, true));
    assert_eq!(lunch_flags(&pool, id(500)).await, (false, false, false));
}

#[sqlx::test(migrations = false)]
async fn the_cascade_never_filters_on_is_deleted(pool: PgPool) {
    let (a, _) = seeded(&pool).await;
    // a lunch already deleted after today, with an attendance that is still live
    seed_lunch(&pool, id(700), a, id(3), day(2), true, id(5)).await;
    assert_eq!(lunch_flags(&pool, id(700)).await, (true, false, false));
    offices::delete(&pool, a, today()).await.unwrap();
    assert_eq!(lunch_flags(&pool, id(700)).await, (true, true, true));
}

#[sqlx::test(migrations = false)]
async fn an_unknown_office_is_zero_rows_and_changes_nothing_a_deleted_one_cascades_again(
    pool: PgPool,
) {
    let (a, _) = seeded(&pool).await;
    assert_eq!(offices::delete(&pool, id(99), today()).await.unwrap(), 0);
    assert_eq!(
        lunch_flags(&pool, id(300)).await,
        (false, false, false),
        "nothing was touched"
    );
    assert_eq!(offices::delete(&pool, a, today()).await.unwrap(), 1);
    // a lunch created for the deleted office afterwards (D-1-19: its recurring rule goes on)
    seed_lunch(&pool, id(800), a, id(3), day(2), false, id(5)).await;
    assert_eq!(
        offices::delete(&pool, a, today()).await.unwrap(),
        1,
        "a deleted office is still found"
    );
    assert_eq!(
        lunch_flags(&pool, id(800)).await,
        (true, true, true),
        "the second delete cascades again"
    );
}

#[sqlx::test(migrations = false)]
async fn the_helper_serves_menus_too_strictly_after_the_date(pool: PgPool) {
    let (_, _) = seeded(&pool).await;
    let mut tx = pool.begin().await.unwrap();
    cancel_lunches_after(&mut tx, Owner::Menu, id(3), today())
        .await
        .unwrap();
    tx.commit().await.unwrap();
    // menu M1: D-1 and D0 stay, D+1 and D+3 go, in every office
    assert_eq!(lunch_flags(&pool, id(100)).await, (false, false, false));
    assert_eq!(lunch_flags(&pool, id(200)).await, (false, false, false));
    for lunch in [300, 400, 500] {
        assert_eq!(
            lunch_flags(&pool, id(lunch)).await,
            (true, true, true),
            "lunch {lunch}"
        );
    }
    assert_eq!(
        lunch_flags(&pool, id(600)).await,
        (false, false, false),
        "M2's lunch stays"
    );
}

#[sqlx::test(migrations = false)]
async fn lists_hide_deleted_offices_a_direct_id_finds_them_and_updates_ignore_the_flag(
    pool: PgPool,
) {
    apply_legacy_schema(&pool).await;
    let (a, b) = (id(1), id(2));
    for (u, c) in [(a, "Rotterdam"), (b, "Rotterdam")] {
        let o = Office {
            uuid: u,
            city: c.into(),
            country: "NL".into(),
            is_deleted: false,
        };
        assert_eq!(
            offices::insert(&pool, &o).await.unwrap(),
            1,
            "two offices may share a city"
        );
    }
    offices::delete(&pool, a, today()).await.unwrap();
    let listed: Vec<Uuid> = offices::get_all(&pool)
        .await
        .unwrap()
        .iter()
        .map(|o| o.uuid)
        .collect();
    assert_eq!(listed, vec![b]);
    assert!(
        offices::get_by_uuid(&pool, a)
            .await
            .unwrap()
            .unwrap()
            .is_deleted
    );
    assert!(offices::get_by_uuid(&pool, id(9)).await.unwrap().is_none());
    let patch = UpdatedOffice {
        city: "Utrecht".into(),
        country: "NL".into(),
    };
    assert_eq!(
        offices::update(&pool, a, &patch).await.unwrap(),
        1,
        "no is_deleted filter"
    );
    assert_eq!(offices::update(&pool, id(9), &patch).await.unwrap(), 0);
    assert_eq!(
        offices::get_by_uuid(&pool, a).await.unwrap().unwrap().city,
        "Utrecht"
    );
}

// ---- the routes

const JSON: Option<&str> = Some("application/json");

/// The real app with its fake Keycloak and clock, which live as long as this value.
struct Running {
    addr: String,
    admin: String,
    normal: String,
    pool: PgPool,
    fake: parity::doubles::keycloak::FakeKeycloak,
    clock: SharedClock,
}

async fn app(pool: PgPool) -> Running {
    let clock = SharedClock::at(chef::domain::clock::FixedClock::on(today()).0);
    let (addr, fake) = real_app(pool.clone(), &clock, "offices-routes").await;
    let admin = fake.token("admin").unwrap().unwrap();
    let normal = fake.token("normal").unwrap().unwrap();
    Running {
        addr,
        admin,
        normal,
        pool,
        fake,
        clock,
    }
}

#[sqlx::test(migrations = false)]
async fn the_wire_shape_and_the_empty_answers(pool: PgPool) {
    let t = app(pool).await;
    let (addr, admin, normal) = (t.addr.clone(), t.admin.clone(), t.normal.clone());
    let created = http_call(
        &addr,
        "POST",
        "/offices",
        Some(&admin),
        JSON,
        br#"{"city":"Rotterdam","country":"Netherlands"}"#,
    )
    .await;
    assert_eq!(
        (created.status, created.content_type, created.body.as_str()),
        (201, None, "")
    );
    let list = http_call(&addr, "GET", "/offices", Some(&normal), None, b"").await;
    assert_eq!(list.status, 200);
    assert_eq!(list.content_type.as_deref(), Some("application/json"));
    let v: serde_json::Value = serde_json::from_str(&list.body).unwrap();
    let uuid = v[0]["uuid"].as_str().unwrap().to_owned();
    assert_eq!(
        list.body,
        format!(
            r#"[{{"uuid":"{uuid}","city":"Rotterdam","country":"Netherlands","isDeleted":false}}]"#
        ),
        "keys in the order uuid, city, country, isDeleted"
    );
    let put = http_call(
        &addr,
        "PUT",
        &format!("/offices/{uuid}"),
        Some(&admin),
        JSON,
        br#"{"city":"R","country":"NL"}"#,
    )
    .await;
    assert_eq!(
        (put.status, put.content_type, put.body.as_str()),
        (200, None, "")
    );
    let del = http_call(
        &addr,
        "DELETE",
        &format!("/offices/{uuid}"),
        Some(&admin),
        None,
        b"",
    )
    .await;
    assert_eq!(
        (del.status, del.content_type, del.body.as_str()),
        (200, None, "")
    );
}

#[sqlx::test(migrations = false)]
async fn authorisation_comes_before_everything(pool: PgPool) {
    let t = app(pool).await;
    let (addr, admin, normal) = (t.addr.clone(), t.admin.clone(), t.normal.clone());
    let a = http_call(&addr, "POST", "/offices", None, JSON, b"{}").await;
    assert_eq!(
        (a.status, a.body.as_str()),
        (401, "Token is not valid or has expired")
    );
    let n = http_call(
        &addr,
        "POST",
        "/offices",
        Some(&normal),
        JSON,
        b"not even json",
    )
    .await;
    assert_eq!(
        (n.status, n.body.as_str()),
        (403, "Administrator rights required"),
        "403 before the body is read"
    );
    let d = http_call(
        &addr,
        "DELETE",
        "/offices/not-a-uuid",
        Some(&normal),
        None,
        b"",
    )
    .await;
    assert_eq!(d.status, 403, "403 before the uuid is checked");
    let ok = http_call(&addr, "GET", "/offices", Some(&admin), None, b"").await;
    assert_eq!(ok.status, 200);
}

#[sqlx::test(migrations = false)]
async fn unknown_offices_wrong_bodies_the_query_uuid_and_wrong_methods(pool: PgPool) {
    let t = app(pool).await;
    let (addr, admin, pool) = (t.addr.clone(), t.admin.clone(), t.pool.clone());
    let ghost = id(99);
    let nf = http_call(
        &addr,
        "GET",
        &format!("/offices/{ghost}"),
        Some(&admin),
        None,
        b"",
    )
    .await;
    assert_eq!(
        (nf.status, nf.content_type, nf.body.as_str()),
        (404, None, "")
    );
    for (m, body) in [
        ("PUT", &br#"{"city":"x","country":"y"}"#[..]),
        ("DELETE", b""),
    ] {
        let r = http_call(
            &addr,
            m,
            &format!("/offices/{ghost}"),
            Some(&admin),
            JSON,
            body,
        )
        .await;
        assert_eq!(
            (r.status, r.content_type, r.body.as_str()),
            (500, None, ""),
            "{m} of an unknown office"
        );
    }
    // POST: every failure is a JSON 400 (the exception, masked), the gate included
    for (ct, body) in [
        (Some("text/plain"), &br#"{"city":"x","country":"y"}"#[..]),
        (JSON, b""),
        (JSON, b"{"),
        (JSON, br#"{"city":"x"}"#),
    ] {
        let r = http_call(&addr, "POST", "/offices", Some(&admin), ct, body).await;
        assert_eq!(r.status, 400, "{ct:?} {body:?}");
        assert_eq!(r.content_type.as_deref(), Some("application/json"));
        assert!(!r.body.is_empty());
    }
    // PUT: the uuid first (text), then the body (text, the message)
    let r = http_call(&addr, "PUT", "/offices/nope", Some(&admin), JSON, b"{").await;
    assert_eq!((r.status, r.body.as_str()), (400, "Invalid UUID"));
    let r = http_call(
        &addr,
        "PUT",
        &format!("/offices/{ghost}"),
        Some(&admin),
        JSON,
        b"{",
    )
    .await;
    assert_eq!(r.status, 400);
    assert!(r.content_type.unwrap().starts_with("text/plain"));
    // the query `uuid` wins over the path on PUT and DELETE, as on GET
    let (a, b) = (id(1), id(2));
    seed_office(&pool, a, "A").await;
    seed_office(&pool, b, "B").await;
    let r = http_call(
        &addr,
        "PUT",
        &format!("/offices/{a}?uuid={b}"),
        Some(&admin),
        JSON,
        br#"{"city":"B2","country":"NL"}"#,
    )
    .await;
    assert_eq!(r.status, 200);
    assert_eq!(
        offices::get_by_uuid(&pool, b).await.unwrap().unwrap().city,
        "B2"
    );
    assert_eq!(
        offices::get_by_uuid(&pool, a).await.unwrap().unwrap().city,
        "A"
    );
    let r = http_call(
        &addr,
        "DELETE",
        &format!("/offices/{a}?uuid={b}"),
        Some(&admin),
        None,
        b"",
    )
    .await;
    assert_eq!(r.status, 200);
    assert!(office_deleted(&pool, b).await && !office_deleted(&pool, a).await);
    // wrong methods
    assert_eq!(
        http_call(
            &addr,
            "POST",
            &format!("/offices/{a}"),
            Some(&admin),
            JSON,
            b"{}"
        )
        .await
        .status,
        405
    );
    assert_eq!(
        http_call(&addr, "PATCH", "/offices", Some(&admin), JSON, b"{}")
            .await
            .status,
        405
    );
}

#[sqlx::test(migrations = false)]
async fn a_database_failure_on_each_route(pool: PgPool) {
    let t = app(pool).await;
    let (addr, admin, pool) = (t.addr.clone(), t.admin.clone(), t.pool.clone());
    let a = id(1);
    seed_office(&pool, a, "A").await;
    // authentication keeps working (it reads `users`); the offices table is what breaks
    sqlx::query("ALTER TABLE offices RENAME TO offices_x")
        .execute(&pool)
        .await
        .unwrap();
    let list = http_call(&addr, "GET", "/offices", Some(&admin), None, b"").await;
    assert_eq!(list.status, 500);
    assert!(list.content_type.unwrap().starts_with("text/plain"));
    assert!(!list.body.is_empty(), "the exception message as text");
    assert_eq!(
        http_call(
            &addr,
            "GET",
            &format!("/offices/{a}"),
            Some(&admin),
            None,
            b""
        )
        .await
        .status,
        500
    );
    assert_eq!(
        http_call(
            &addr,
            "DELETE",
            &format!("/offices/{a}"),
            Some(&admin),
            None,
            b""
        )
        .await
        .status,
        500
    );
    let post = http_call(
        &addr,
        "POST",
        "/offices",
        Some(&admin),
        JSON,
        br#"{"city":"x","country":"y"}"#,
    )
    .await;
    assert_eq!(post.status, 400);
    assert_eq!(post.content_type.as_deref(), Some("application/json"));
    let put = http_call(
        &addr,
        "PUT",
        &format!("/offices/{a}"),
        Some(&admin),
        JSON,
        br#"{"city":"x","country":"y"}"#,
    )
    .await;
    assert_eq!(put.status, 400);
    assert!(put.content_type.unwrap().starts_with("text/plain"));
}

#[sqlx::test(migrations = false)]
async fn a_city_longer_than_the_column_is_a_database_error_as_in_the_legacy(pool: PgPool) {
    let t = app(pool).await;
    let (addr, admin, pool) = (t.addr.clone(), t.admin.clone(), t.pool.clone());
    let long = "x".repeat(51);
    let body = format!(r#"{{"city":"{long}","country":"NL"}}"#);
    let post = http_call(
        &addr,
        "POST",
        "/offices",
        Some(&admin),
        JSON,
        body.as_bytes(),
    )
    .await;
    assert_eq!(post.status, 400);
    assert_eq!(post.content_type.as_deref(), Some("application/json"));
    let a = id(1);
    seed_office(&pool, a, "A").await;
    let put = http_call(
        &addr,
        "PUT",
        &format!("/offices/{a}"),
        Some(&admin),
        JSON,
        body.as_bytes(),
    )
    .await;
    assert_eq!(put.status, 400);
    assert!(put.content_type.unwrap().starts_with("text/plain"));
    assert_eq!(
        offices::get_all(&pool).await.unwrap().len(),
        1,
        "nothing was written"
    );
}

#[sqlx::test(migrations = false)]
async fn the_delete_takes_today_from_the_services_clock(pool: PgPool) {
    let t = app(pool).await;
    apply_seed(&t.pool).await;
    // the clock moves to D+1: the lunch of D+1 is now "today" and stays, D+3 goes
    t.clock.advance(86_400);
    let admin = t.fake.token("admin").unwrap().unwrap();
    let r = http_call(
        &t.addr,
        "DELETE",
        &format!("/offices/{}", id(1)),
        Some(&admin),
        None,
        b"",
    )
    .await;
    assert_eq!(r.status, 200);
    assert_eq!(
        lunch_flags(&t.pool, id(300)).await,
        (false, false, false),
        "D+1 is today now"
    );
    assert_eq!(
        lunch_flags(&t.pool, id(400)).await,
        (true, true, true),
        "D+3 is after today"
    );
}

async fn apply_seed(pool: &PgPool) {
    let (a, m, u) = (id(1), id(3), id(5));
    seed_office(pool, a, "A").await;
    seed_menu(pool, m).await;
    seed_person(pool, u).await;
    for (n, d) in [(10u128, -1i64), (20, 0), (30, 1), (40, 3)] {
        seed_lunch(pool, id(n * 10), a, m, day(d), false, u).await;
    }
}

#[sqlx::test(migrations = false)]
async fn the_cascade_and_the_office_update_are_one_transaction(pool: PgPool) {
    let t = app(pool).await;
    apply_seed(&t.pool).await;
    // the office update fails (a trigger, DDL in a test only): the lunches must stay live
    sqlx::query("CREATE FUNCTION refuse() RETURNS trigger AS $$ BEGIN RAISE EXCEPTION 'refused'; END $$ LANGUAGE plpgsql")
        .execute(&t.pool).await.unwrap();
    sqlx::query(
        "CREATE TRIGGER refuse BEFORE UPDATE ON offices FOR EACH ROW EXECUTE FUNCTION refuse()",
    )
    .execute(&t.pool)
    .await
    .unwrap();
    let r = http_call(
        &t.addr,
        "DELETE",
        &format!("/offices/{}", id(1)),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    assert_eq!(r.status, 500);
    assert_eq!(
        lunch_flags(&t.pool, id(300)).await,
        (false, false, false),
        "rolled back with the office"
    );
    assert_eq!(lunch_flags(&t.pool, id(400)).await, (false, false, false));
}

#[sqlx::test(migrations = false)]
async fn a_body_over_axums_default_limit_reaches_the_handler_as_in_ktor(pool: PgPool) {
    let t = app(pool).await;
    let big = format!(
        r#"{{"city":"{}","country":"NL"}}"#,
        "x".repeat(3 * 1024 * 1024)
    );
    let post = http_call(
        &t.addr,
        "POST",
        "/offices",
        Some(&t.admin),
        JSON,
        big.as_bytes(),
    )
    .await;
    assert_eq!(
        post.status, 400,
        "the database refuses the city, not axum's 413"
    );
    assert_eq!(post.content_type.as_deref(), Some("application/json"));
    // the uuid is still checked before the body is read
    let put = http_call(
        &t.addr,
        "PUT",
        "/offices/not-a-uuid",
        Some(&t.admin),
        JSON,
        big.as_bytes(),
    )
    .await;
    assert_eq!((put.status, put.body.as_str()), (400, "Invalid UUID"));
}

#[sqlx::test(migrations = false)]
async fn a_clock_far_ahead_leaves_every_seeded_lunch_alone(pool: PgPool) {
    // The service's today is 2099-01-11 and the lunches are around 2099-01-01. A delete that read
    // the machine's own date (always before 2099) would cancel all of them, now and later: the
    // date is the injected clock's.
    let base = NaiveDate::from_ymd_opt(2099, 1, 1).unwrap();
    let clock = SharedClock::at(chef::domain::clock::FixedClock::on(base).0);
    let (addr, fake) = real_app(pool.clone(), &clock, "offices-far").await;
    let (a, m, u) = (id(1), id(3), id(5));
    seed_office(&pool, a, "A").await;
    seed_menu(&pool, m).await;
    seed_person(&pool, u).await;
    for (n, d) in [(10u128, -1i64), (20, 0), (30, 1), (40, 3)] {
        seed_lunch(&pool, id(n * 10), a, m, base + Duration::days(d), false, u).await;
    }
    clock.advance(10 * 86_400);
    let admin = fake.token("admin").unwrap().unwrap();
    let r = http_call(
        &addr,
        "DELETE",
        &format!("/offices/{a}"),
        Some(&admin),
        None,
        b"",
    )
    .await;
    assert_eq!(r.status, 200);
    for lunch in [100, 200, 300, 400] {
        assert_eq!(
            lunch_flags(&pool, id(lunch)).await,
            (false, false, false),
            "lunch {lunch}"
        );
    }
}

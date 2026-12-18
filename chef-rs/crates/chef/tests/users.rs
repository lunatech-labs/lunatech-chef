//! U-03: what the golden does not cover, through the real app: first-login enrolment (D-1-10),
//! the race of two first requests, a deleted user's `/me` (D-1-17), authorisation inside the
//! handlers and the order of the checks, the transaction of the delete, database failures.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use chef::domain::clock::FixedClock;
use chrono::Duration;
use common::*;
use parity::doubles::clock::SharedClock;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

const JSON: Option<&str> = Some("application/json");

fn id(n: u128) -> Uuid {
    uuid_in(0x4000, n)
}

async fn get(t: &Running, token: &str, path: &str) -> HttpAnswer {
    http_call(&t.addr, "GET", path, Some(token), None, b"").await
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

async fn attendances_of(pool: &PgPool, user: Uuid) -> Vec<(Uuid, Option<bool>, bool)> {
    sqlx::query_as("SELECT schedule_uuid, is_attending, is_deleted FROM attendances WHERE user_uuid = $1 ORDER BY schedule_uuid")
        .bind(user)
        .fetch_all(pool)
        .await
        .unwrap()
}

async fn count(pool: &PgPool, table: &str) -> i64 {
    let sql = match table {
        "users" => "SELECT count(*) FROM users",
        _ => "SELECT count(*) FROM attendances",
    };
    sqlx::query_scalar(sql).fetch_one(pool).await.unwrap()
}

/// Two offices, a menu, a person who holds the seeded attendances, and lunches around `base`.
async fn seed_lunches(pool: &PgPool, base: chrono::NaiveDate) -> [Uuid; 5] {
    let (o1, o2, m, p) = (id(1), id(2), id(3), id(4));
    seed_office(pool, o1, "O1").await;
    seed_office(pool, o2, "O2").await;
    seed_menu(pool, m).await;
    seed_person(pool, p).await;
    let lunches = [id(100), id(200), id(300), id(400), id(500)];
    seed_lunch(pool, lunches[0], o1, m, base - Duration::days(1), false, p).await;
    seed_lunch(pool, lunches[1], o1, m, base, false, p).await;
    seed_lunch(pool, lunches[2], o1, m, base + Duration::days(1), false, p).await;
    seed_lunch(pool, lunches[3], o2, m, base + Duration::days(1), true, p).await; // cancelled
    seed_lunch(pool, lunches[4], o2, m, base + Duration::days(3), false, p).await;
    lunches
}

#[sqlx::test(migrations = false)]
async fn the_first_login_enrols_the_user_in_every_lunch_from_today_cancelled_ones_too(
    pool: PgPool,
) {
    let t = running(pool, "users-first").await;
    let lunches = seed_lunches(&t.pool, capture_day()).await;
    let me = get(&t, &t.normal, "/me").await;
    assert_eq!(me.status, 200);
    assert_eq!(me.content_type.as_deref(), Some("application/json"));
    let v = json_of(&me);
    let uuid = v["uuid"].as_str().unwrap().to_owned();
    assert_eq!(
        me.body,
        format!(
            r#"{{"isAdmin":false,"uuid":"{uuid}","name":"Normal User","emailAddress":"normal.user@lunatech.nl","officeUuid":"","optOutLunches":false}}"#
        ),
        "key order and an empty office"
    );
    let user: Uuid = uuid.parse().unwrap();
    let rows = attendances_of(&t.pool, user).await;
    let mut want: Vec<Uuid> = lunches[1..].to_vec(); // D0, D+1, the cancelled D+1, D+3: not D-1
    want.sort();
    assert_eq!(rows.iter().map(|r| r.0).collect::<Vec<_>>(), want);
    assert!(
        rows.iter().all(|r| r.1.is_none() && !r.2),
        "not answered, not deleted"
    );
    // a second `/me` neither creates nor enrols again
    let again = json_of(&get(&t, &t.normal, "/me").await);
    assert_eq!(again["uuid"], uuid.as_str());
    assert_eq!(attendances_of(&t.pool, user).await.len(), 4);
    assert_eq!(
        count(&t.pool, "users").await,
        2,
        "the seeded person and the new user"
    );
    // an admin token: the same, with isAdmin from the token
    let admin = json_of(&get(&t, &t.admin, "/me").await);
    assert_eq!(
        (admin["isAdmin"].clone(), admin["name"].clone()),
        (json!(true), json!("Admin User"))
    );
}

#[sqlx::test(migrations = false)]
async fn today_is_the_services_clock_not_the_machines(pool: PgPool) {
    // lunches around 2099-01-11 and a clock on that day: the machine's own date is far before
    // them all, and would enrol the user in every one
    let base = chrono::NaiveDate::from_ymd_opt(2099, 1, 11).unwrap();
    let clock = SharedClock::at(FixedClock::on(base).0);
    let (addr, fake) = real_app(pool.clone(), &clock, "users-far").await;
    let lunches = seed_lunches(&pool, base).await;
    let token = fake.token("normal").unwrap().unwrap();
    let v = json_of(&http_call(&addr, "GET", "/me", Some(&token), None, b"").await);
    let user: Uuid = v["uuid"].as_str().unwrap().parse().unwrap();
    let mut want: Vec<Uuid> = lunches[1..].to_vec();
    want.sort();
    assert_eq!(
        attendances_of(&pool, user)
            .await
            .iter()
            .map(|r| r.0)
            .collect::<Vec<_>>(),
        want
    );
}

#[sqlx::test(migrations = false)]
async fn a_deleted_user_is_found_by_email_and_stays_deleted(pool: PgPool) {
    let t = running(pool, "users-deleted").await;
    seed_lunches(&t.pool, capture_day()).await;
    let (normal, _) = login(&t).await;
    assert_eq!(
        http_call(
            &t.addr,
            "DELETE",
            &format!("/users/{normal}"),
            Some(&t.admin),
            None,
            b""
        )
        .await
        .status,
        200
    );
    let (users, atts) = (
        count(&t.pool, "users").await,
        count(&t.pool, "attendances").await,
    );
    let me = get(&t, &t.normal, "/me").await;
    assert_eq!(
        me.status, 200,
        "D-1-17: the returning colleague can sign in"
    );
    assert_eq!(json_of(&me)["uuid"], normal.to_string());
    assert_eq!(
        (
            count(&t.pool, "users").await,
            count(&t.pool, "attendances").await
        ),
        (users, atts),
        "no new account, no enrolment"
    );
    // every attendance of the deleted user is deleted, and the user still manages their own uuid
    assert!(attendances_of(&t.pool, normal).await.iter().all(|r| r.2));
    let own = get(&t, &t.normal, &format!("/users/{normal}")).await;
    assert_eq!(
        (own.status, json_of(&own)["isDeleted"].clone()),
        (200, json!(true))
    );
    let put = http_call(
        &t.addr,
        "PUT",
        &format!("/users/{normal}"),
        Some(&t.normal),
        JSON,
        br#"{"optOutLunches":true}"#,
    )
    .await;
    assert_eq!(put.status, 200);
}

#[sqlx::test(migrations = false)]
async fn the_email_is_looked_up_exactly_so_another_case_is_another_user(pool: PgPool) {
    let t = running(pool, "users-case").await;
    login(&t).await;
    let mut claims = t.fake.claims("normal").unwrap();
    claims["email"] = json!("Normal.User@lunatech.nl");
    let token = t.fake.sign(&claims).unwrap();
    let v = json_of(&get(&t, &token, "/me").await);
    assert_eq!(v["name"], "Normal User");
    assert_eq!(v["emailAddress"], "Normal.User@lunatech.nl");
    assert_eq!(
        count(&t.pool, "users").await,
        3,
        "admin, normal, and the upper-case one"
    );
}

#[sqlx::test(migrations = false)]
async fn a_creation_that_fails_is_a_500_text_and_leaves_nothing(pool: PgPool) {
    let t = running(pool, "users-long").await;
    seed_lunches(&t.pool, capture_day()).await;
    let before = (
        count(&t.pool, "users").await,
        count(&t.pool, "attendances").await,
    );
    let mut claims = t.fake.claims("normal").unwrap();
    claims["email"] = json!(format!("{}@lunatech.nl", "x".repeat(120)));
    let token = t.fake.sign(&claims).unwrap();
    let r = get(&t, &token, "/me").await;
    assert_eq!(
        r.status, 500,
        "no `try` around /me: the engine's 500 with the message"
    );
    assert!(r.content_type.unwrap().starts_with("text/plain"));
    assert!(!r.body.is_empty());
    assert_eq!(
        (
            count(&t.pool, "users").await,
            count(&t.pool, "attendances").await
        ),
        before,
        "rolled back"
    );
}

#[sqlx::test(migrations = false)]
async fn the_loser_of_a_first_login_race_gets_the_winners_row(pool: PgPool) {
    let t = running(pool, "users-race").await;
    seed_lunches(&t.pool, capture_day()).await;
    // the winner: a transaction that has inserted the user and not committed
    let winner = id(900);
    let mut tx = t.pool.begin().await.unwrap();
    sqlx::query("INSERT INTO users (uuid, name, email_address, is_deleted) VALUES ($1, 'Winner', 'normal.user@lunatech.nl', false)")
        .bind(winner)
        .execute(&mut *tx)
        .await
        .unwrap();
    let (addr, token) = (t.addr.clone(), t.normal.clone());
    let request =
        tokio::spawn(async move { http_call(&addr, "GET", "/me", Some(&token), None, b"").await });
    // the request looked the email up (nothing visible), and its insert waits on the winner's
    // transaction at the unique index: this database, a transaction-id wait, an INSERT INTO users
    let mut waiting = false;
    for _ in 0..400 {
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock' AND wait_event = 'transactionid' AND query LIKE 'INSERT INTO users%'",
        )
        .fetch_one(&t.pool)
        .await
        .unwrap();
        if n > 0 {
            waiting = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert!(
        waiting,
        "the first request never blocked on the unique index"
    );
    assert!(
        !request.is_finished(),
        "the request must still be waiting for the winner"
    );
    tx.commit().await.unwrap();
    let r = request.await.unwrap();
    assert_eq!(r.status, 200);
    let v = json_of(&r);
    assert_eq!(
        (v["uuid"].clone(), v["name"].clone()),
        (json!(winner.to_string()), json!("Winner"))
    );
    assert!(
        attendances_of(&t.pool, winner).await.is_empty(),
        "the loser's enrolment was rolled back"
    );
    assert_eq!(
        count(&t.pool, "users").await,
        2,
        "the seeded person and the winner"
    );
}

#[sqlx::test(migrations = false)]
async fn two_simultaneous_first_requests_make_one_user_and_one_enrolment(pool: PgPool) {
    let t = running(pool, "users-two").await;
    seed_lunches(&t.pool, capture_day()).await;
    let (a, b) = tokio::join!(get(&t, &t.normal, "/me"), get(&t, &t.normal, "/me"));
    assert_eq!((a.status, b.status), (200, 200));
    assert_eq!(json_of(&a)["uuid"], json_of(&b)["uuid"]);
    let user: Uuid = json_of(&a)["uuid"].as_str().unwrap().parse().unwrap();
    assert_eq!(attendances_of(&t.pool, user).await.len(), 4);
    assert_eq!(count(&t.pool, "users").await, 2);
}

#[sqlx::test(migrations = false)]
async fn a_user_made_by_post_is_found_by_me_with_no_enrolment(pool: PgPool) {
    let t = running(pool, "users-post").await;
    seed_lunches(&t.pool, capture_day()).await;
    let body = br#"{"name":"Posted Name","emailAddress":"normal.user@lunatech.nl"}"#;
    assert_eq!(
        http_call(&t.addr, "POST", "/users", Some(&t.admin), JSON, body)
            .await
            .status,
        201
    );
    let me = json_of(&get(&t, &t.normal, "/me").await);
    assert_eq!(me["name"], "Posted Name");
    let user: Uuid = me["uuid"].as_str().unwrap().parse().unwrap();
    assert!(attendances_of(&t.pool, user).await.is_empty());
}

#[sqlx::test(migrations = false)]
async fn the_list_is_by_name_without_deleted_users_and_ids_find_deleted_ones(pool: PgPool) {
    let t = running(pool, "users-list").await;
    let (normal, admin) = login(&t).await;
    let list = get(&t, &t.admin, "/users").await;
    assert_eq!(list.content_type.as_deref(), Some("application/json"));
    assert_eq!(
        list.body,
        format!(
            r#"[{{"uuid":"{admin}","name":"Admin User","emailAddress":"admin.user@lunatech.nl","officeUuid":null,"optOutLunches":false,"isInactive":false,"isDeleted":false}},{{"uuid":"{normal}","name":"Normal User","emailAddress":"normal.user@lunatech.nl","officeUuid":null,"optOutLunches":false,"isInactive":false,"isDeleted":false}}]"#
        )
    );
    // a user whose email sorts before the others but whose name sorts after them: the list is
    // `ORDER BY name`, not by email
    let zed = br#"{"name":"Zed Last","emailAddress":"a@x.y"}"#;
    assert_eq!(
        http_call(&t.addr, "POST", "/users", Some(&t.admin), JSON, zed)
            .await
            .status,
        201
    );
    let ordered: Vec<String> = json_of(&get(&t, &t.admin, "/users").await)
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(ordered, ["Admin User", "Normal User", "Zed Last"]);
    http_call(
        &t.addr,
        "DELETE",
        &format!("/users/{normal}"),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    let names: Vec<String> = json_of(&get(&t, &t.admin, "/users").await)
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names, ["Admin User", "Zed Last"]);
    let one = json_of(&get(&t, &t.admin, &format!("/users/{normal}")).await);
    assert_eq!(one["isDeleted"], true);
    assert_eq!(
        get(&t, &t.admin, &format!("/users/{}", id(77)))
            .await
            .status,
        404
    );
}

#[sqlx::test(migrations = false)]
async fn who_may_do_what_and_in_which_order_the_checks_run(pool: PgPool) {
    let t = running(pool, "users-auth").await;
    let (normal, admin) = login(&t).await;
    let forbidden = |a: &HttpAnswer| (a.status, a.body.clone());
    let f = (403u16, "Administrator rights required".to_owned());
    // admin only: the list, POST (before the body), DELETE (after the uuid)
    assert_eq!(forbidden(&get(&t, &t.normal, "/users").await), f);
    assert_eq!(
        forbidden(
            &http_call(
                &t.addr,
                "POST",
                "/users",
                Some(&t.normal),
                JSON,
                b"not even json"
            )
            .await
        ),
        f
    );
    assert_eq!(
        forbidden(
            &http_call(
                &t.addr,
                "DELETE",
                &format!("/users/{admin}"),
                Some(&t.normal),
                None,
                b""
            )
            .await
        ),
        f
    );
    let bad = http_call(&t.addr, "DELETE", "/users/nope", Some(&t.normal), None, b"").await;
    assert_eq!(
        (bad.status, bad.body.as_str()),
        (400, "Invalid UUID"),
        "the uuid comes before the admin check"
    );
    // own profile or admin: GET and PUT
    assert_eq!(
        get(&t, &t.normal, &format!("/users/{normal}")).await.status,
        200
    );
    assert_eq!(
        forbidden(&get(&t, &t.normal, &format!("/users/{admin}")).await),
        f
    );
    assert_eq!(
        get(&t, &t.admin, &format!("/users/{normal}")).await.status,
        200
    );
    let put_other = http_call(
        &t.addr,
        "PUT",
        &format!("/users/{admin}"),
        Some(&t.normal),
        JSON,
        b"{ not json",
    )
    .await;
    assert_eq!(
        forbidden(&put_other),
        f,
        "the ownership check comes before the body"
    );
    let nope = http_call(
        &t.addr,
        "PUT",
        "/users/nope",
        Some(&t.normal),
        JSON,
        b"{ not json",
    )
    .await;
    assert_eq!((nope.status, nope.body.as_str()), (400, "Invalid UUID"));
    // an unknown id: nothing to find, nothing to update (an admin may manage anyone)
    let ghost = id(55);
    assert_eq!(
        get(&t, &t.admin, &format!("/users/{ghost}")).await.status,
        404
    );
    let put = http_call(
        &t.addr,
        "PUT",
        &format!("/users/{ghost}"),
        Some(&t.admin),
        JSON,
        br#"{"optOutLunches":true}"#,
    )
    .await;
    assert_eq!(
        (put.status, put.content_type, put.body.as_str()),
        (500, None, "")
    );
    let del = http_call(
        &t.addr,
        "DELETE",
        &format!("/users/{ghost}"),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    assert_eq!(
        (del.status, del.content_type, del.body.as_str()),
        (500, None, "")
    );
    // wrong methods and the public paths
    assert_eq!(
        http_call(&t.addr, "PATCH", "/users", Some(&t.admin), JSON, b"{}")
            .await
            .status,
        405
    );
    assert_eq!(
        http_call(&t.addr, "POST", "/me", Some(&t.admin), JSON, b"{}")
            .await
            .status,
        405
    );
    assert_eq!(
        http_call(&t.addr, "GET", "/me", None, None, b"")
            .await
            .status,
        401
    );
}

#[sqlx::test(migrations = false)]
async fn the_update_sets_both_columns_and_the_office_must_exist(pool: PgPool) {
    let t = running(pool, "users-put").await;
    let (normal, admin) = login(&t).await;
    let office = id(1);
    seed_office(&t.pool, office, "O").await;
    let put = |who: &str, uuid: Uuid, body: String| {
        let (addr, who) = (t.addr.clone(), who.to_owned());
        async move {
            http_call(
                &addr,
                "PUT",
                &format!("/users/{uuid}"),
                Some(&who),
                JSON,
                body.as_bytes(),
            )
            .await
        }
    };
    let r = put(
        &t.normal,
        normal,
        json!({"officeUuid": office, "optOutLunches": true}).to_string(),
    )
    .await;
    assert_eq!((r.status, r.content_type, r.body.as_str()), (200, None, ""));
    let me = json_of(&get(&t, &t.normal, "/me").await);
    assert_eq!(
        (me["officeUuid"].clone(), me["optOutLunches"].clone()),
        (json!(office.to_string()), json!(true))
    );
    // only the office: the opt-out goes back to false (D-1-12's twin)
    put(&t.normal, normal, json!({"officeUuid": office}).to_string()).await;
    assert_eq!(
        json_of(&get(&t, &t.normal, "/me").await)["optOutLunches"],
        false
    );
    // nothing: the office is cleared; an admin edits someone else's profile
    let r = put(&t.admin, normal, "{}".to_owned()).await;
    assert_eq!(r.status, 200);
    assert_eq!(json_of(&get(&t, &t.normal, "/me").await)["officeUuid"], "");
    // an office that does not exist: the foreign key, inside the try: a 400 with the message
    let r = put(&t.admin, admin, json!({"officeUuid": id(404)}).to_string()).await;
    assert_eq!(r.status, 400);
    assert!(r.content_type.unwrap().starts_with("text/plain"));
    assert!(!r.body.is_empty());
}

#[sqlx::test(migrations = false)]
async fn post_creates_an_admins_user_and_fails_as_text(pool: PgPool) {
    let t = running(pool, "users-post-cases").await;
    let office = id(1);
    seed_office(&t.pool, office, "O").await;
    let post = |body: Value| {
        let (addr, admin) = (t.addr.clone(), t.admin.clone());
        async move {
            http_call(
                &addr,
                "POST",
                "/users",
                Some(&admin),
                JSON,
                body.to_string().as_bytes(),
            )
            .await
        }
    };
    let ok = post(json!({"name": "Ann", "emailAddress": "ann@x.y", "officeUuid": office, "optOutLunches": true})).await;
    assert_eq!(
        (ok.status, ok.content_type, ok.body.as_str()),
        (201, None, "")
    );
    let list = json_of(&get(&t, &t.admin, "/users").await);
    let ann = &list.as_array().unwrap()[0];
    assert_eq!(
        (
            ann["name"].clone(),
            ann["officeUuid"].clone(),
            ann["optOutLunches"].clone()
        ),
        (json!("Ann"), json!(office.to_string()), json!(true))
    );
    for (what, body) in [
        (
            "a duplicate email",
            json!({"name": "Ann 2", "emailAddress": "ann@x.y"}),
        ),
        (
            "an unknown office",
            json!({"name": "B", "emailAddress": "b@x.y", "officeUuid": id(404)}),
        ),
        ("a missing field", json!({"name": "B"})),
        (
            "a name over 100 characters",
            json!({"name": "n".repeat(101), "emailAddress": "c@x.y"}),
        ),
    ] {
        let r = post(body).await;
        assert_eq!(r.status, 400, "{what}");
        assert!(r.content_type.unwrap().starts_with("text/plain"), "{what}");
        assert!(!r.body.is_empty(), "{what}");
    }
    assert_eq!(count(&t.pool, "users").await, 1);
}

#[sqlx::test(migrations = false)]
async fn the_delete_is_one_transaction_and_failures_are_texts(pool: PgPool) {
    let t = running(pool, "users-delete").await;
    seed_lunches(&t.pool, capture_day()).await;
    let (normal, _) = login(&t).await;
    // the attendances update is the second statement: break it, the user update is rolled back
    sqlx::query("ALTER TABLE attendances RENAME TO attendances_x")
        .execute(&t.pool)
        .await
        .unwrap();
    let r = http_call(
        &t.addr,
        "DELETE",
        &format!("/users/{normal}"),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    assert_eq!(r.status, 500, "no try around the delete");
    assert!(r.content_type.unwrap().starts_with("text/plain"));
    let user = json_of(&get(&t, &t.admin, &format!("/users/{normal}")).await);
    assert_eq!(user["isDeleted"], false, "rolled back with the attendances");
    sqlx::query("ALTER TABLE attendances_x RENAME TO attendances")
        .execute(&t.pool)
        .await
        .unwrap();
    // a trigger that refuses every write to users: POST and PUT are 400 text, /me of a new user 500
    sqlx::query("CREATE FUNCTION refuse() RETURNS trigger AS $$ BEGIN RAISE EXCEPTION 'refused'; END $$ LANGUAGE plpgsql")
        .execute(&t.pool).await.unwrap();
    sqlx::query("CREATE TRIGGER refuse BEFORE INSERT OR UPDATE ON users FOR EACH ROW EXECUTE FUNCTION refuse()")
        .execute(&t.pool).await.unwrap();
    let post = http_call(
        &t.addr,
        "POST",
        "/users",
        Some(&t.admin),
        JSON,
        br#"{"name":"A","emailAddress":"a@x.y"}"#,
    )
    .await;
    assert_eq!(post.status, 400);
    let put = http_call(
        &t.addr,
        "PUT",
        &format!("/users/{normal}"),
        Some(&t.admin),
        JSON,
        br#"{}"#,
    )
    .await;
    assert_eq!(put.status, 400);
    let del = http_call(
        &t.addr,
        "DELETE",
        &format!("/users/{normal}"),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    assert_eq!(del.status, 500);
    for r in [&post, &put, &del] {
        assert!(r.content_type.as_deref().unwrap().starts_with("text/plain"));
    }
    let mut claims = t.fake.claims("normal").unwrap();
    claims["email"] = json!("new.person@lunatech.nl");
    let me = get(&t, &t.fake.sign(&claims).unwrap(), "/me").await;
    assert_eq!(me.status, 500);
    assert_eq!(
        attendances_of(&t.pool, normal)
            .await
            .iter()
            .filter(|r| r.2)
            .count(),
        0
    );
}

#[sqlx::test(migrations = false)]
async fn a_user_that_is_not_a_uuid_or_has_a_bad_body_gets_the_legacys_400s(pool: PgPool) {
    let t = running(pool, "users-400").await;
    let (normal, _) = login(&t).await;
    for path in ["/users/nope", "/users/%FF"] {
        let r = get(&t, &t.admin, path).await;
        assert_eq!((r.status, r.body.as_str()), (400, "Invalid UUID"), "{path}");
    }
    for body in [
        &b"{"[..],
        b"",
        br#"{"optOutLunches":"yes"}"#,
        br#"{"officeUuid":"nope"}"#,
    ] {
        let r = http_call(
            &t.addr,
            "PUT",
            &format!("/users/{normal}"),
            Some(&t.admin),
            JSON,
            body,
        )
        .await;
        assert_eq!(r.status, 400, "{body:?}");
        assert!(r.content_type.unwrap().starts_with("text/plain"));
    }
}

#[sqlx::test(migrations = false)]
async fn a_failed_enrolment_takes_the_new_user_back_with_it(pool: PgPool) {
    let t = running(pool, "users-atomic").await;
    seed_lunches(&t.pool, capture_day()).await;
    // the attendances insert is the last step of the creation: refuse it
    sqlx::query("CREATE FUNCTION refuse() RETURNS trigger AS $$ BEGIN RAISE EXCEPTION 'refused'; END $$ LANGUAGE plpgsql")
        .execute(&t.pool).await.unwrap();
    sqlx::query(
        "CREATE TRIGGER refuse BEFORE INSERT ON attendances FOR EACH ROW EXECUTE FUNCTION refuse()",
    )
    .execute(&t.pool)
    .await
    .unwrap();
    let users = count(&t.pool, "users").await;
    let r = get(&t, &t.normal, "/me").await;
    assert_eq!(r.status, 500);
    assert_eq!(
        count(&t.pool, "users").await,
        users,
        "the user is inserted inside the transaction"
    );
}

#[sqlx::test(migrations = false)]
async fn a_database_failure_on_the_two_gets_is_a_500_text(pool: PgPool) {
    let t = running(pool, "users-gets").await;
    let (normal, _) = login(&t).await;
    // authentication reads `users` first, so the table cannot simply break: it becomes a view over
    // the real table whose filter refuses exactly the two statements under test (`current_query()`)
    sqlx::query("ALTER TABLE users RENAME TO users_x")
        .execute(&t.pool)
        .await
        .unwrap();
    sqlx::query("CREATE FUNCTION gate() RETURNS boolean AS $$ BEGIN IF current_query() ILIKE '%order by name%' OR current_query() ILIKE '%where uuid = %' THEN RAISE EXCEPTION 'refused'; END IF; RETURN true; END $$ LANGUAGE plpgsql")
        .execute(&t.pool).await.unwrap();
    sqlx::query("CREATE VIEW users AS SELECT * FROM users_x WHERE gate()")
        .execute(&t.pool)
        .await
        .unwrap();
    assert_eq!(
        get(&t, &t.normal, "/me").await.status,
        200,
        "the lookup by email still works"
    );
    for path in ["/users".to_owned(), format!("/users/{normal}")] {
        let r = get(&t, &t.admin, &path).await;
        assert_eq!(r.status, 500, "{path}");
        assert!(r.content_type.unwrap().starts_with("text/plain"), "{path}");
        assert!(!r.body.is_empty(), "{path}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_caller_with_no_stored_user_manages_nobody_but_an_admin_does(pool: PgPool) {
    let t = running(pool, "users-closed").await;
    let (_, admin) = login(&t).await;
    // a verified caller who has not made a first `/me` has no stored user: not "own" for anyone
    let mut claims = t.fake.claims("normal").unwrap();
    claims["email"] = json!("never.seen@lunatech.nl");
    let stranger = t.fake.sign(&claims).unwrap();
    let r = get(&t, &stranger, &format!("/users/{admin}")).await;
    assert_eq!(
        (r.status, r.body.as_str()),
        (403, "Administrator rights required")
    );
    let r = get(&t, &stranger, &format!("/users/{}", id(1))).await;
    assert_eq!(
        r.status, 403,
        "an unknown uuid is a 403 too, before the lookup"
    );
}

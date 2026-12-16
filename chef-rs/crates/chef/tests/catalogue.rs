//! U-02: what the golden does not cover, through the real app: the Kotlin defaults of a partial
//! update, the dish delete's two statements, half-written menus (no transaction), a deleted dish
//! inside a menu, the menu delete's cascade with the service clock, database failures, the two
//! kinds of uuid parsing, who may read and who may write, and the wire shapes.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use chef::store::{dishes, menus};
use chrono::Duration;
use common::*;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

const JSON: Option<&str> = Some("application/json");

fn id(n: u128) -> Uuid {
    Uuid::from_u128(0x2000_0000_0000_4000_8000_0000_0000_0000 + n)
}

fn json_of(a: &HttpAnswer) -> Value {
    serde_json::from_str(&a.body).unwrap_or_else(|e| panic!("{e}: {}", a.body))
}

async fn post_dish(t: &Running, name: &str) -> Uuid {
    let body = json!({"name": name}).to_string();
    let r = http_call(
        &t.addr,
        "POST",
        "/dishes",
        Some(&t.admin),
        JSON,
        body.as_bytes(),
    )
    .await;
    assert_eq!(r.status, 201);
    let list = http_call(&t.addr, "GET", "/dishes", Some(&t.admin), None, b"").await;
    let v = json_of(&list);
    let d = v
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["name"] == name)
        .unwrap();
    d["uuid"].as_str().unwrap().parse().unwrap()
}

async fn post_menu(t: &Running, name: &str, dishes: &[Value]) -> HttpAnswer {
    let body = json!({"name": name, "dishesUuids": dishes}).to_string();
    http_call(
        &t.addr,
        "POST",
        "/menus",
        Some(&t.admin),
        JSON,
        body.as_bytes(),
    )
    .await
}

async fn menu_uuid(t: &Running, name: &str) -> Uuid {
    let v = json_of(&http_call(&t.addr, "GET", "/menus", Some(&t.admin), None, b"").await);
    let m = v
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == name)
        .unwrap();
    m["uuid"].as_str().unwrap().parse().unwrap()
}

async fn menu_dishes(t: &Running, uuid: Uuid) -> Vec<String> {
    let r = http_call(
        &t.addr,
        "GET",
        &format!("/menus/{uuid}"),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    let mut d: Vec<String> = json_of(&r)["dishesUuids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d.as_str().unwrap().to_owned())
        .collect();
    d.sort();
    d
}

#[sqlx::test(migrations = false)]
async fn a_partial_update_resets_every_field_to_its_default_and_the_wire_shape_is_the_legacys(
    pool: PgPool,
) {
    let t = running(pool, "cat-dish").await;
    let body = br#"{"name":"Soup","description":"Hot","isVegetarian":true,"hasNuts":true}"#;
    assert_eq!(
        http_call(&t.addr, "POST", "/dishes", Some(&t.admin), JSON, body)
            .await
            .status,
        201
    );
    let list = http_call(&t.addr, "GET", "/dishes", Some(&t.admin), None, b"").await;
    assert_eq!(list.content_type.as_deref(), Some("application/json"));
    let d = json_of(&list)[0].clone();
    let uuid = d["uuid"].as_str().unwrap().to_owned();
    assert_eq!(
        list.body,
        format!(
            r#"[{{"uuid":"{uuid}","name":"Soup","description":"Hot","isVegetarian":true,"isHalal":false,"hasNuts":true,"hasSeafood":false,"hasPork":false,"hasBeef":false,"isGlutenFree":false,"isLactoseFree":false,"isDeleted":false}}]"#
        ),
        "key order of the legacy's Dish"
    );
    let put = http_call(
        &t.addr,
        "PUT",
        &format!("/dishes/{uuid}"),
        Some(&t.admin),
        JSON,
        br#"{"name":"Soup"}"#,
    )
    .await;
    assert_eq!(
        (put.status, put.content_type, put.body.as_str()),
        (200, None, "")
    );
    let after = json_of(
        &http_call(
            &t.addr,
            "GET",
            &format!("/dishes/{uuid}"),
            Some(&t.admin),
            None,
            b"",
        )
        .await,
    );
    assert_eq!(after["description"], "");
    assert_eq!(
        after["isVegetarian"], false,
        "D-1-12: the flags go back to false"
    );
    assert_eq!(after["hasNuts"], false);
}

#[sqlx::test(migrations = false)]
async fn lists_are_ordered_by_name_and_hide_deleted_rows_while_ids_find_them(pool: PgPool) {
    let t = running(pool, "cat-order").await;
    let (c, a, b) = (
        post_dish(&t, "Gamma").await,
        post_dish(&t, "Alpha").await,
        post_dish(&t, "Beta").await,
    );
    let names = |v: &Value| {
        v.as_array()
            .unwrap()
            .iter()
            .map(|d| d["name"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let list = json_of(&http_call(&t.addr, "GET", "/dishes", Some(&t.admin), None, b"").await);
    assert_eq!(names(&list), ["Alpha", "Beta", "Gamma"]);
    http_call(
        &t.addr,
        "DELETE",
        &format!("/dishes/{b}"),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    let list = json_of(&http_call(&t.addr, "GET", "/dishes", Some(&t.admin), None, b"").await);
    assert_eq!(names(&list), ["Alpha", "Gamma"]);
    let one = json_of(
        &http_call(
            &t.addr,
            "GET",
            &format!("/dishes/{b}"),
            Some(&t.admin),
            None,
            b"",
        )
        .await,
    );
    assert_eq!(one["isDeleted"], true, "R-1-15: still found by its id");
    let _ = (a, c);
    for name in ["Zeta", "Eta", "Theta"] {
        post_menu(&t, name, &[]).await;
    }
    let menus = json_of(&http_call(&t.addr, "GET", "/menus", Some(&t.admin), None, b"").await);
    assert_eq!(names(&menus), ["Eta", "Theta", "Zeta"]);
    let eta = menu_uuid(&t, "Eta").await;
    assert_eq!(
        http_call(
            &t.addr,
            "DELETE",
            &format!("/menus/{eta}"),
            Some(&t.admin),
            None,
            b""
        )
        .await
        .status,
        200
    );
    let menus = json_of(&http_call(&t.addr, "GET", "/menus", Some(&t.admin), None, b"").await);
    assert_eq!(names(&menus), ["Theta", "Zeta"]);
    let one = json_of(
        &http_call(
            &t.addr,
            "GET",
            &format!("/menus/{eta}"),
            Some(&t.admin),
            None,
            b"",
        )
        .await,
    );
    assert_eq!(one["isDeleted"], true);
    assert_eq!(
        http_call(
            &t.addr,
            "GET",
            &format!("/menus/{}", id(99)),
            Some(&t.admin),
            None,
            b""
        )
        .await
        .status,
        404
    );
}

#[sqlx::test(migrations = false)]
async fn deleting_a_dish_removes_it_from_every_menu_even_when_the_flag_update_fails(pool: PgPool) {
    let t = running(pool, "cat-dish-delete").await;
    let (soup, bread) = (post_dish(&t, "Soup").await, post_dish(&t, "Bread").await);
    post_menu(&t, "M", &[json!(soup), json!(bread)]).await;
    let m = menu_uuid(&t, "M").await;
    assert_eq!(menu_dishes(&t, m).await.len(), 2);
    // the legacy runs two statements with no transaction, the association delete first: when the
    // flag update is refused (a trigger, DDL in a test only) the dish has left the menu anyway
    sqlx::query("CREATE FUNCTION refuse() RETURNS trigger AS $$ BEGIN RAISE EXCEPTION 'refused'; END $$ LANGUAGE plpgsql")
        .execute(&t.pool).await.unwrap();
    sqlx::query(
        "CREATE TRIGGER refuse BEFORE UPDATE ON dishes FOR EACH ROW EXECUTE FUNCTION refuse()",
    )
    .execute(&t.pool)
    .await
    .unwrap();
    let r = http_call(
        &t.addr,
        "DELETE",
        &format!("/dishes/{soup}"),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    assert_eq!(r.status, 500, "an exception no handler catches");
    assert_eq!(
        menu_dishes(&t, m).await,
        vec![bread.to_string()],
        "R-1-14 happened before the failure"
    );
    sqlx::query("DROP TRIGGER refuse ON dishes")
        .execute(&t.pool)
        .await
        .unwrap();
    // an unknown dish: nothing to flag, a 500 with no body
    let r = http_call(
        &t.addr,
        "DELETE",
        &format!("/dishes/{}", id(7)),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    assert_eq!((r.status, r.content_type, r.body.as_str()), (500, None, ""));
}

#[sqlx::test(migrations = false)]
async fn a_dish_deleted_before_the_menu_is_made_is_still_in_it_and_a_dish_may_repeat(pool: PgPool) {
    let t = running(pool, "cat-deleted-dish").await;
    let (soup, bread) = (post_dish(&t, "Soup").await, post_dish(&t, "Bread").await);
    http_call(
        &t.addr,
        "DELETE",
        &format!("/dishes/{soup}"),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    // the foreign key allows a deleted dish; no unique key stops a repeat
    let r = post_menu(&t, "M", &[json!(soup), json!(bread), json!(bread)]).await;
    assert_eq!(r.status, 201);
    let m = menu_uuid(&t, "M").await;
    assert_eq!(menu_dishes(&t, m).await.len(), 3);
    let info = json_of(
        &http_call(
            &t.addr,
            "GET",
            &format!("/menusWithDishesInfo/{m}"),
            Some(&t.normal),
            None,
            b"",
        )
        .await,
    );
    let dishes = info["dishes"].as_array().unwrap();
    assert_eq!(dishes.len(), 3);
    assert!(
        dishes
            .iter()
            .any(|d| d["uuid"] == soup.to_string() && d["isDeleted"] == true)
    );
    assert_eq!(dishes.iter().filter(|d| d["name"] == "Bread").count(), 2);
}

#[sqlx::test(migrations = false)]
async fn a_menu_post_that_fails_halfway_leaves_the_menu_and_the_dishes_before_the_failure(
    pool: PgPool,
) {
    let t = running(pool, "cat-half-post").await;
    let (soup, bread) = (post_dish(&t, "Soup").await, post_dish(&t, "Bread").await);
    // a dish that does not exist: the foreign key fails at the second element
    let r = post_menu(&t, "Ghost", &[json!(soup), json!(id(9)), json!(bread)]).await;
    assert_eq!(r.status, 400);
    assert!(r.content_type.unwrap().starts_with("text/plain"));
    let m = menu_uuid(&t, "Ghost").await;
    assert_eq!(
        menu_dishes(&t, m).await,
        vec![soup.to_string()],
        "D-1-13: half written"
    );
    // a null element: Kotlin's parameter check, after the dishes before it
    let r = post_menu(&t, "Nulled", &[json!(bread), Value::Null, json!(soup)]).await;
    assert_eq!(r.status, 400);
    assert!(r.content_type.unwrap().starts_with("text/plain"));
    // the text is the constant of the store, not pinned by any oracle: status and type only
    let m = menu_uuid(&t, "Nulled").await;
    assert_eq!(menu_dishes(&t, m).await, vec![bread.to_string()]);
}

#[sqlx::test(migrations = false)]
async fn a_menu_put_replaces_the_dishes_and_a_failure_leaves_fewer(pool: PgPool) {
    let t = running(pool, "cat-put").await;
    let (soup, bread, fish) = (
        post_dish(&t, "Soup").await,
        post_dish(&t, "Bread").await,
        post_dish(&t, "Fish").await,
    );
    post_menu(&t, "M", &[json!(soup)]).await;
    let m = menu_uuid(&t, "M").await;
    let put = |body: Value| {
        let (addr, admin) = (t.addr.clone(), t.admin.clone());
        async move {
            http_call(
                &addr,
                "PUT",
                &format!("/menus/{m}"),
                Some(&admin),
                JSON,
                body.to_string().as_bytes(),
            )
            .await
        }
    };
    let r = put(json!({"name": "M2", "dishesUuids": [bread, fish]})).await;
    assert_eq!((r.status, r.content_type, r.body.as_str()), (200, None, ""));
    let mut want = vec![bread.to_string(), fish.to_string()];
    want.sort();
    assert_eq!(menu_dishes(&t, m).await, want);
    // a missing dish second: the name is set, the old dishes are gone, the first new one is in
    let r = put(json!({"name": "M3", "dishesUuids": [soup, id(9)]})).await;
    assert_eq!(r.status, 400);
    assert_eq!(menu_dishes(&t, m).await, vec![soup.to_string()]);
    // a null element is a NOT NULL violation of the database here, not Kotlin's check
    let r = put(json!({"name": "M4", "dishesUuids": [Value::Null]})).await;
    assert_eq!(r.status, 400);
    assert_ne!(r.body, menus::NULL_DISH_MESSAGE);
    assert!(
        menu_dishes(&t, m).await.is_empty(),
        "the old dishes were already deleted"
    );
    let one = json_of(
        &http_call(
            &t.addr,
            "GET",
            &format!("/menus/{m}"),
            Some(&t.admin),
            None,
            b"",
        )
        .await,
    );
    assert_eq!(one["name"], "M4");
    // an unknown menu: the count is 0 and no association is touched
    other_menu_untouched(&t, soup).await;
}

async fn other_menu_untouched(t: &Running, soup: Uuid) {
    post_menu(t, "Other", &[json!(soup)]).await;
    let other = menu_uuid(t, "Other").await;
    let r = http_call(
        &t.addr,
        "PUT",
        &format!("/menus/{}", id(5)),
        Some(&t.admin),
        JSON,
        format!(r#"{{"name":"x","dishesUuids":["{soup}"]}}"#).as_bytes(),
    )
    .await;
    assert_eq!(
        (r.status, r.content_type, r.body.as_str()),
        (500, None, ""),
        "no association is inserted for a menu that does not exist (it would be a foreign key error: 400)"
    );
    assert_eq!(menu_dishes(t, other).await, vec![soup.to_string()]);
}

#[sqlx::test(migrations = false)]
async fn the_menu_delete_cancels_future_lunches_by_the_service_clock(pool: PgPool) {
    let t = running(pool, "cat-cascade").await;
    let (o, m1, m2, u) = (id(1), id(2), id(3), id(4));
    seed_office(&t.pool, o, "O").await;
    seed_menu(&t.pool, m1).await;
    seed_menu(&t.pool, m2).await;
    seed_person(&t.pool, u).await;
    let today = capture_day();
    for (n, d) in [(10u128, -1i64), (20, 0), (30, 1), (40, 3)] {
        seed_lunch(
            &t.pool,
            id(n * 10),
            o,
            m1,
            today + Duration::days(d),
            false,
            u,
        )
        .await;
    }
    seed_lunch(&t.pool, id(500), o, m2, today + Duration::days(1), false, u).await;
    let r = http_call(
        &t.addr,
        "DELETE",
        &format!("/menus/{m1}"),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    assert_eq!(r.status, 200);
    assert_eq!(lunch_flags(&t.pool, id(100)).await, (false, false, false));
    assert_eq!(
        lunch_flags(&t.pool, id(200)).await,
        (false, false, false),
        "today stays"
    );
    assert_eq!(lunch_flags(&t.pool, id(300)).await, (true, true, true));
    assert_eq!(lunch_flags(&t.pool, id(400)).await, (true, true, true));
    assert_eq!(
        lunch_flags(&t.pool, id(500)).await,
        (false, false, false),
        "another menu's lunch"
    );
    // unknown menu: 500, empty
    let r = http_call(
        &t.addr,
        "DELETE",
        &format!("/menus/{}", id(8)),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    assert_eq!((r.status, r.body.as_str()), (500, ""));
}

#[sqlx::test(migrations = false)]
async fn the_two_kinds_of_uuid_parsing_and_the_404s(pool: PgPool) {
    let t = running(pool, "cat-uuid").await;
    for path in ["/dishes/nope", "/menus/nope"] {
        for (m, body) in [
            ("GET", &b""[..]),
            ("DELETE", b""),
            ("PUT", br#"{"name":"x","dishesUuids":[]}"#),
        ] {
            let r = http_call(&t.addr, m, path, Some(&t.admin), JSON, body).await;
            assert_eq!(
                (r.status, r.body.as_str()),
                (400, "Invalid UUID"),
                "{m} {path}"
            );
        }
    }
    // `/menusWithDishesInfo/{uuid}` is `UUID.fromString`: the JVM's texts, still a 400 text
    for (path, want) in [
        ("/menusWithDishesInfo/nope", "Invalid UUID string: nope"),
        (
            &format!("/menusWithDishesInfo/{}", "1".repeat(37)),
            "UUID string too large",
        ),
    ] {
        let r = http_call(&t.addr, "GET", path, Some(&t.normal), None, b"").await;
        assert_eq!((r.status, r.body.as_str()), (400, want), "{path}");
        assert!(r.content_type.unwrap().starts_with("text/plain"));
    }
    // Java accepts a short form that `toUUIDOrNull` routes also accept: an unknown menu, a 404
    let r = http_call(
        &t.addr,
        "GET",
        "/menusWithDishesInfo/1-2-3-4-5",
        Some(&t.normal),
        None,
        b"",
    )
    .await;
    assert_eq!((r.status, r.body.as_str()), (404, ""));
    // the query `uuid` wins over the path value here too
    post_menu(&t, "M", &[]).await;
    let m = menu_uuid(&t, "M").await;
    let r = http_call(
        &t.addr,
        "GET",
        &format!("/menusWithDishesInfo/nope?uuid={m}"),
        Some(&t.normal),
        None,
        b"",
    )
    .await;
    assert_eq!(r.status, 200);
    assert_eq!(json_of(&r)["name"], "M");
}

#[sqlx::test(migrations = false)]
async fn who_may_read_and_who_may_write(pool: PgPool) {
    let t = running(pool, "cat-auth").await;
    for path in ["/dishes", "/menus", "/menusWithDishesInfo"] {
        assert_eq!(
            http_call(&t.addr, "GET", path, Some(&t.normal), None, b"")
                .await
                .status,
            200,
            "{path}"
        );
        let anon = http_call(&t.addr, "GET", path, None, None, b"").await;
        assert_eq!(
            (anon.status, anon.body.as_str()),
            (401, "Token is not valid or has expired"),
            "{path}"
        );
    }
    for (m, path) in [
        ("POST", "/dishes"),
        ("POST", "/menus"),
        ("PUT", &format!("/dishes/{}", id(1))),
        ("DELETE", &format!("/menus/{}", id(1))),
    ] {
        let r = http_call(&t.addr, m, path, Some(&t.normal), JSON, b"{").await;
        assert_eq!(
            (r.status, r.body.as_str()),
            (403, "Administrator rights required"),
            "{m} {path}"
        );
    }
    // a write on the read-only view is no route: 405
    for m in ["POST", "PUT", "DELETE"] {
        let r = http_call(
            &t.addr,
            m,
            "/menusWithDishesInfo",
            Some(&t.admin),
            JSON,
            b"{}",
        )
        .await;
        assert_eq!(r.status, 405, "{m}");
    }
}

#[sqlx::test(migrations = false)]
async fn bad_bodies_and_columns_that_are_too_short_are_400_text(pool: PgPool) {
    let t = running(pool, "cat-bodies").await;
    for (path, body) in [
        ("/dishes", &br#"{"description":"no name"}"#[..]),
        ("/dishes", b""),
        ("/dishes", br#"{"name":"x","isHalal":"yes"}"#),
        ("/menus", br#"{"name":"x"}"#),
        ("/menus", br#"{"name":"x","dishesUuids":["nope"]}"#),
    ] {
        let r = http_call(&t.addr, "POST", path, Some(&t.admin), JSON, body).await;
        assert_eq!(r.status, 400, "{path} {body:?}");
        assert!(r.content_type.unwrap().starts_with("text/plain"));
    }
    let long_name = "x".repeat(101);
    let long_desc = "x".repeat(201);
    for body in [
        json!({"name": long_name}),
        json!({"name": "ok", "description": long_desc}),
    ] {
        let r = http_call(
            &t.addr,
            "POST",
            "/dishes",
            Some(&t.admin),
            JSON,
            body.to_string().as_bytes(),
        )
        .await;
        assert_eq!(r.status, 400, "varchar(100) and varchar(200)");
    }
    assert!(
        json_of(&http_call(&t.addr, "GET", "/dishes", Some(&t.admin), None, b"").await)
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrations = false)]
async fn a_database_failure_on_each_route(pool: PgPool) {
    let t = running(pool, "cat-db").await;
    let dish = post_dish(&t, "Soup").await;
    post_menu(&t, "M", &[json!(dish)]).await;
    let m = menu_uuid(&t, "M").await;
    sqlx::query("ALTER TABLE dishes RENAME TO dishes_x")
        .execute(&t.pool)
        .await
        .unwrap();
    sqlx::query("ALTER TABLE menus RENAME TO menus_x")
        .execute(&t.pool)
        .await
        .unwrap();
    for (method, path, body, want) in [
        ("GET", "/dishes".to_owned(), "", 500),
        ("GET", format!("/dishes/{dish}"), "", 500),
        ("POST", "/dishes".to_owned(), r#"{"name":"x"}"#, 400),
        ("PUT", format!("/dishes/{dish}"), r#"{"name":"x"}"#, 400),
        ("DELETE", format!("/dishes/{dish}"), "", 500),
        ("GET", "/menus".to_owned(), "", 500),
        ("GET", format!("/menus/{m}"), "", 500),
        (
            "POST",
            "/menus".to_owned(),
            r#"{"name":"x","dishesUuids":[]}"#,
            400,
        ),
        (
            "PUT",
            format!("/menus/{m}"),
            r#"{"name":"x","dishesUuids":[]}"#,
            400,
        ),
        ("DELETE", format!("/menus/{m}"), "", 500),
        ("GET", "/menusWithDishesInfo".to_owned(), "", 500),
        ("GET", format!("/menusWithDishesInfo/{m}"), "", 500),
    ] {
        let r = http_call(
            &t.addr,
            method,
            &path,
            Some(&t.admin),
            JSON,
            body.as_bytes(),
        )
        .await;
        assert_eq!(r.status, want, "{method} {path}");
        assert!(
            r.content_type.unwrap().starts_with("text/plain"),
            "{method} {path}: the message as text"
        );
        assert!(!r.body.is_empty());
    }
}

#[sqlx::test(migrations = false)]
async fn the_stores_answer_the_legacy_counts(pool: PgPool) {
    let t = running(pool, "cat-store").await;
    // an unknown dish or menu is zero rows, not an error
    assert_eq!(dishes::delete(&t.pool, id(1)).await.unwrap(), 0);
    assert_eq!(
        menus::delete(&t.pool, id(1), capture_day()).await.unwrap(),
        0
    );
    assert!(dishes::get_by_uuid(&t.pool, id(1)).await.unwrap().is_none());
    assert!(menus::get_by_uuid(&t.pool, id(1)).await.unwrap().is_none());
}

#[sqlx::test(migrations = false)]
async fn updates_and_deletes_ignore_the_deleted_flag_and_every_dish_flag_is_stored(pool: PgPool) {
    let t = running(pool, "cat-flags").await;
    let flags = [
        "isVegetarian",
        "isHalal",
        "hasNuts",
        "hasSeafood",
        "hasPork",
        "hasBeef",
        "isGlutenFree",
        "isLactoseFree",
    ];
    let all = json!({"name": "All", "description": "d", "isVegetarian": true, "isHalal": true, "hasNuts": true,
        "hasSeafood": true, "hasPork": true, "hasBeef": true, "isGlutenFree": true, "isLactoseFree": true});
    assert_eq!(
        http_call(
            &t.addr,
            "POST",
            "/dishes",
            Some(&t.admin),
            JSON,
            all.to_string().as_bytes()
        )
        .await
        .status,
        201
    );
    let d = post_dish_id(&t, "All").await;
    let one = json_of(
        &http_call(
            &t.addr,
            "GET",
            &format!("/dishes/{d}"),
            Some(&t.admin),
            None,
            b"",
        )
        .await,
    );
    for k in flags {
        assert_eq!(one[k], true, "POST stores {k}");
    }
    // a flag at a time through PUT, each read back (a column swapped in the update shows)
    for k in flags {
        let mut body = json!({"name": "All"});
        body[k] = json!(true);
        let r = http_call(
            &t.addr,
            "PUT",
            &format!("/dishes/{d}"),
            Some(&t.admin),
            JSON,
            body.to_string().as_bytes(),
        )
        .await;
        assert_eq!(r.status, 200);
        let got = json_of(
            &http_call(
                &t.addr,
                "GET",
                &format!("/dishes/{d}"),
                Some(&t.admin),
                None,
                b"",
            )
            .await,
        );
        for other in flags {
            assert_eq!(got[other], other == k, "PUT with only {k}: {other}");
        }
    }
    // a deleted dish: still updated (200) and deleted again (200), as the legacy has no filter
    assert_eq!(
        http_call(
            &t.addr,
            "DELETE",
            &format!("/dishes/{d}"),
            Some(&t.admin),
            None,
            b""
        )
        .await
        .status,
        200
    );
    assert_eq!(
        http_call(
            &t.addr,
            "DELETE",
            &format!("/dishes/{d}"),
            Some(&t.admin),
            None,
            b""
        )
        .await
        .status,
        200
    );
    let r = http_call(
        &t.addr,
        "PUT",
        &format!("/dishes/{d}"),
        Some(&t.admin),
        JSON,
        br#"{"name":"Back"}"#,
    )
    .await;
    assert_eq!(r.status, 200);
    assert_eq!(
        json_of(
            &http_call(
                &t.addr,
                "GET",
                &format!("/dishes/{d}"),
                Some(&t.admin),
                None,
                b""
            )
            .await
        )["isDeleted"],
        true
    );
    // the same for a menu, and the read-only view finds it by id
    post_menu(&t, "M", &[]).await;
    let m = menu_uuid(&t, "M").await;
    assert_eq!(
        http_call(
            &t.addr,
            "DELETE",
            &format!("/menus/{m}"),
            Some(&t.admin),
            None,
            b""
        )
        .await
        .status,
        200
    );
    assert_eq!(
        http_call(
            &t.addr,
            "DELETE",
            &format!("/menus/{m}"),
            Some(&t.admin),
            None,
            b""
        )
        .await
        .status,
        200,
        "a deleted menu is deleted again"
    );
    let view = http_call(
        &t.addr,
        "GET",
        &format!("/menusWithDishesInfo/{m}"),
        Some(&t.normal),
        None,
        b"",
    )
    .await;
    assert_eq!(view.status, 200, "found by id although deleted");
    assert_eq!(
        view.body,
        format!(r#"{{"uuid":"{m}","name":"M","dishes":[]}}"#),
        "keys uuid, name, dishes"
    );
    let one = http_call(
        &t.addr,
        "GET",
        &format!("/menus/{m}"),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    assert_eq!(
        one.body,
        format!(r#"{{"uuid":"{m}","name":"M","dishesUuids":[],"isDeleted":true}}"#),
        "keys uuid, name, dishesUuids, isDeleted"
    );
}

/// The uuid of the dish with this name (the list is by name; the dish may be deleted later).
async fn post_dish_id(t: &Running, name: &str) -> Uuid {
    let list = http_call(&t.addr, "GET", "/dishes", Some(&t.admin), None, b"").await;
    let v = json_of(&list);
    let d = v
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["name"] == name)
        .unwrap();
    d["uuid"].as_str().unwrap().parse().unwrap()
}

#[sqlx::test(migrations = false)]
async fn the_menu_delete_is_one_transaction(pool: PgPool) {
    let t = running(pool, "cat-menu-tx").await;
    let (o, m, u) = (id(1), id(2), id(3));
    seed_office(&t.pool, o, "O").await;
    seed_menu(&t.pool, m).await;
    seed_person(&t.pool, u).await;
    seed_lunch(
        &t.pool,
        id(300),
        o,
        m,
        capture_day() + Duration::days(1),
        false,
        u,
    )
    .await;
    // the menu update fails (a trigger, DDL in a test only): the cascade must be rolled back
    sqlx::query("CREATE FUNCTION refuse() RETURNS trigger AS $$ BEGIN RAISE EXCEPTION 'refused'; END $$ LANGUAGE plpgsql")
        .execute(&t.pool).await.unwrap();
    sqlx::query(
        "CREATE TRIGGER refuse BEFORE UPDATE ON menus FOR EACH ROW EXECUTE FUNCTION refuse()",
    )
    .execute(&t.pool)
    .await
    .unwrap();
    let r = http_call(
        &t.addr,
        "DELETE",
        &format!("/menus/{m}"),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    assert_eq!(r.status, 500);
    assert_eq!(
        lunch_flags(&t.pool, id(300)).await,
        (false, false, false),
        "rolled back with the menu"
    );
}

#[sqlx::test(migrations = false)]
async fn the_menu_delete_takes_today_from_the_services_clock_far_from_the_machines(pool: PgPool) {
    // today is 2099-01-11 and the lunches are around 2099-01-01: a delete that read the machine's
    // own date (always before 2099) would cancel all of them
    let base = chrono::NaiveDate::from_ymd_opt(2099, 1, 1).unwrap();
    let clock =
        parity::doubles::clock::SharedClock::at(chef::domain::clock::FixedClock::on(base).0);
    let (addr, fake) = real_app(pool.clone(), &clock, "cat-far").await;
    let (o, m, u) = (id(1), id(2), id(3));
    seed_office(&pool, o, "O").await;
    seed_menu(&pool, m).await;
    seed_person(&pool, u).await;
    for (n, d) in [(10u128, -1i64), (20, 0), (30, 1), (40, 3)] {
        seed_lunch(&pool, id(n * 10), o, m, base + Duration::days(d), false, u).await;
    }
    clock.advance(10 * 86_400);
    let admin = fake.token("admin").unwrap().unwrap();
    let r = http_call(
        &addr,
        "DELETE",
        &format!("/menus/{m}"),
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

#[sqlx::test(migrations = false)]
async fn unknown_dishes_and_the_order_of_the_checks_on_menu_put(pool: PgPool) {
    let t = running(pool, "cat-unknown").await;
    let ghost = id(77);
    let nf = http_call(
        &t.addr,
        "GET",
        &format!("/dishes/{ghost}"),
        Some(&t.admin),
        None,
        b"",
    )
    .await;
    assert_eq!(
        (nf.status, nf.content_type, nf.body.as_str()),
        (404, None, "")
    );
    let put = http_call(
        &t.addr,
        "PUT",
        &format!("/dishes/{ghost}"),
        Some(&t.admin),
        JSON,
        br#"{"name":"x"}"#,
    )
    .await;
    assert_eq!(
        (put.status, put.content_type, put.body.as_str()),
        (500, None, ""),
        "no row updated"
    );
    // the uuid is checked before the body, on dishes and on menus
    for path in ["/dishes/nope", "/menus/nope"] {
        let r = http_call(&t.addr, "PUT", path, Some(&t.admin), JSON, b"{ not json").await;
        assert_eq!((r.status, r.body.as_str()), (400, "Invalid UUID"), "{path}");
    }
}

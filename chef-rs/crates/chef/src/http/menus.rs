//! `routes/Menus.kt`: the five menu routes, behind `adminOnlyWrites`. `POST` and `PUT` answer their
//! failures as text (the exception message); the menu `delete` is the one transaction.

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use serde::Serialize;
use uuid::Uuid;

use super::auth::AdminOnlyWrites;
use super::body::receive_request;
use super::decode::{LegacyParams, uuid_param};
use super::errors::{empty, invalid_uuid, json_of, not_found, store_failed, text};
use super::requests::{new_menu, updated_menu};
use crate::AppState;
use crate::domain::menu::MenuWithDishesUuid;
use crate::store;

/// The wire shape of a menu with its dish uuids (`domain/MenuWithDishesUuid.kt`, `isDeleted` last).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MenuJson<'a> {
    uuid: Uuid,
    name: &'a str,
    dishes_uuids: &'a [Uuid],
    is_deleted: bool,
}

impl<'a> From<&'a MenuWithDishesUuid> for MenuJson<'a> {
    fn from(m: &'a MenuWithDishesUuid) -> Self {
        MenuJson {
            uuid: m.uuid,
            name: &m.name,
            dishes_uuids: &m.dishes_uuids,
            is_deleted: m.is_deleted,
        }
    }
}

/// `get { call.respond(OK, menusService.getAll()) }`
async fn list(State(state): State<AppState>, _: AdminOnlyWrites) -> Response {
    match store::menus::get_all(&state.pool).await {
        Ok(menus) => {
            let wire: Vec<MenuJson<'_>> = menus.iter().map(MenuJson::from).collect();
            json_of(StatusCode::OK, &wire)
        }
        Err(e) => store_failed("menus", &e),
    }
}

/// `post { try { receive; insert; 201 when the count is the list's size } catch (Exception) { 400
/// with the message as text } }`: the menu row and the dishes before a failing one stay written.
async fn create(
    State(state): State<AppState>,
    _: AdminOnlyWrites,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let rejected = |message: String| {
        tracing::error!("Error creating a Menu");
        text(StatusCode::BAD_REQUEST, message)
    };
    let new = match receive_request(&headers, &body).and_then(|j| new_menu(&j)) {
        Ok(n) => n,
        Err(e) => return rejected(e.message()),
    };
    match store::menus::insert(&state.pool, Uuid::new_v4(), &new.name, &new.dishes_uuids).await {
        Ok(n) if n == new.dishes_uuids.len() => empty(StatusCode::CREATED),
        // the count check of the legacy: unreachable (the count is the list's size)
        Ok(_) => empty(StatusCode::INTERNAL_SERVER_ERROR),
        Err(e) => rejected(e.to_string()),
    }
}

/// `get { toUUIDOrNull ?: 400 "Invalid UUID"; getByUuid; 404 when none }`
async fn get_one(
    State(state): State<AppState>,
    _: AdminOnlyWrites,
    LegacyParams(params): LegacyParams,
) -> Response {
    let Some(uuid) = uuid_param(&params) else {
        return invalid_uuid();
    };
    match store::menus::get_by_uuid(&state.pool, uuid).await {
        Ok(Some(menu)) => json_of(StatusCode::OK, &MenuJson::from(&menu)),
        Ok(None) => not_found(),
        Err(e) => store_failed("menus", &e),
    }
}

/// `put { try { uuid; receive; update; 200 or 500 } catch (Exception) { 400 with the message as
/// text } }`: the uuid is checked **before** the body.
async fn update(
    State(state): State<AppState>,
    _: AdminOnlyWrites,
    LegacyParams(params): LegacyParams,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let rejected = |message: String| {
        tracing::error!("Error updating a Menu");
        text(StatusCode::BAD_REQUEST, message)
    };
    let Some(uuid) = uuid_param(&params) else {
        return invalid_uuid();
    };
    let updated = match receive_request(&headers, &body).and_then(|j| updated_menu(&j)) {
        Ok(u) => u,
        Err(e) => return rejected(e.message()),
    };
    match store::menus::update(&state.pool, uuid, &updated).await {
        Ok(1) => empty(StatusCode::OK),
        Ok(_) => empty(StatusCode::INTERNAL_SERVER_ERROR),
        Err(e) => rejected(e.to_string()),
    }
}

/// `delete { toUUIDOrNull; delete (one transaction, the cascade first); 200 or 500 }`
async fn remove(
    State(state): State<AppState>,
    _: AdminOnlyWrites,
    LegacyParams(params): LegacyParams,
) -> Response {
    let Some(uuid) = uuid_param(&params) else {
        return invalid_uuid();
    };
    match store::menus::delete(&state.pool, uuid, state.clock.today()).await {
        Ok(1) => empty(StatusCode::OK),
        Ok(_) => empty(StatusCode::INTERNAL_SERVER_ERROR),
        Err(e) => store_failed("menus", &e),
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/menus", get(list).post(create))
        .route("/menus/{uuid}", get(get_one).put(update).delete(remove))
}

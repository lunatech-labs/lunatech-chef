//! `routes/Dishes.kt`: the five dish routes, behind `adminOnlyWrites`. Copied from `http::offices`
//! (the gold example); the differences are the legacy's: `POST` answers its failures as **text**
//! (the exception message), not as JSON.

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
use super::requests::{new_dish, updated_dish};
use crate::AppState;
use crate::domain::dish::Dish;
use crate::store;

/// The wire shape of a dish (`domain/Dish.kt`, in its field order); `pub(crate)` because
/// `/menusWithDishesInfo` nests it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DishJson<'a> {
    uuid: Uuid,
    name: &'a str,
    description: &'a str,
    is_vegetarian: bool,
    is_halal: bool,
    has_nuts: bool,
    has_seafood: bool,
    has_pork: bool,
    has_beef: bool,
    is_gluten_free: bool,
    is_lactose_free: bool,
    is_deleted: bool,
}

impl<'a> From<&'a Dish> for DishJson<'a> {
    fn from(d: &'a Dish) -> Self {
        DishJson {
            uuid: d.uuid,
            name: &d.name,
            description: &d.description,
            is_vegetarian: d.is_vegetarian,
            is_halal: d.is_halal,
            has_nuts: d.has_nuts,
            has_seafood: d.has_seafood,
            has_pork: d.has_pork,
            has_beef: d.has_beef,
            is_gluten_free: d.is_gluten_free,
            is_lactose_free: d.is_lactose_free,
            is_deleted: d.is_deleted,
        }
    }
}

/// `get { call.respond(OK, dishesService.getAll()) }`
async fn list(State(state): State<AppState>, _: AdminOnlyWrites) -> Response {
    match store::dishes::get_all(&state.pool).await {
        Ok(dishes) => {
            let wire: Vec<DishJson<'_>> = dishes.iter().map(DishJson::from).collect();
            json_of(StatusCode::OK, &wire)
        }
        Err(e) => store_failed("dishes", &e),
    }
}

/// `post { try { receive; insert; 201 } catch (Exception) { 400 with the message as text } }`
async fn create(
    State(state): State<AppState>,
    _: AdminOnlyWrites,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let rejected = |message: String| {
        tracing::error!("Error creating a new Dish");
        text(StatusCode::BAD_REQUEST, message)
    };
    let new = match receive_request(&headers, &body).and_then(|j| new_dish(&j)) {
        Ok(n) => n,
        Err(e) => return rejected(e.message()),
    };
    let dish = Dish {
        uuid: Uuid::new_v4(),
        name: new.name,
        description: new.description,
        is_vegetarian: new.is_vegetarian,
        is_halal: new.is_halal,
        has_nuts: new.has_nuts,
        has_seafood: new.has_seafood,
        has_pork: new.has_pork,
        has_beef: new.has_beef,
        is_gluten_free: new.is_gluten_free,
        is_lactose_free: new.is_lactose_free,
        is_deleted: false,
    };
    match store::dishes::insert(&state.pool, &dish).await {
        Ok(1) => empty(StatusCode::CREATED),
        // the count check of the legacy: unreachable (an insert is one row or an exception)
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
    match store::dishes::get_by_uuid(&state.pool, uuid).await {
        Ok(Some(dish)) => json_of(StatusCode::OK, &DishJson::from(&dish)),
        Ok(None) => not_found(),
        Err(e) => store_failed("dishes", &e),
    }
}

/// `put { try { uuid (400 "Invalid UUID"); receive; update; 200 or 500 } catch (Exception) { 400
/// with the message as text } }`: the uuid is checked **before** the body.
async fn update(
    State(state): State<AppState>,
    _: AdminOnlyWrites,
    LegacyParams(params): LegacyParams,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let rejected = |message: String| {
        tracing::error!("Error updating a Dish");
        text(StatusCode::BAD_REQUEST, message)
    };
    let Some(uuid) = uuid_param(&params) else {
        return invalid_uuid();
    };
    let updated = match receive_request(&headers, &body).and_then(|j| updated_dish(&j)) {
        Ok(u) => u,
        Err(e) => return rejected(e.message()),
    };
    match store::dishes::update(&state.pool, uuid, &updated).await {
        Ok(1) => empty(StatusCode::OK),
        Ok(_) => empty(StatusCode::INTERNAL_SERVER_ERROR),
        Err(e) => rejected(e.to_string()),
    }
}

/// `delete { toUUIDOrNull; delete (two statements, no transaction); 200 or 500 }`
async fn remove(
    State(state): State<AppState>,
    _: AdminOnlyWrites,
    LegacyParams(params): LegacyParams,
) -> Response {
    let Some(uuid) = uuid_param(&params) else {
        return invalid_uuid();
    };
    match store::dishes::delete(&state.pool, uuid).await {
        Ok(1) => empty(StatusCode::OK),
        Ok(_) => empty(StatusCode::INTERNAL_SERVER_ERROR),
        Err(e) => store_failed("dishes", &e),
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/dishes", get(list).post(create))
        .route("/dishes/{uuid}", get(get_one).put(update).delete(remove))
}

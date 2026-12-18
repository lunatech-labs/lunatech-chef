//! `routes/MenusWithDishesInfo.kt`: menus with their dishes in full, read only, behind
//! `authenticate` alone (any signed-in user): the `Principal` extractor, not `AdminOnlyWrites`.

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use serde::Serialize;
use uuid::Uuid;

use super::auth::Principal;
use super::decode::{LegacyParams, uuid_from_string};
use super::dishes::DishJson;
use super::errors::{json_of, not_found, store_failed, text};
use crate::AppState;
use crate::domain::menu::MenuWithDishes;
use crate::store;

/// The wire shape of a menu with its dishes (`MenuWithDishes`: `uuid`, `name`, `dishes`).
#[derive(Serialize)]
pub(crate) struct MenuWithDishesJson<'a> {
    uuid: Uuid,
    name: &'a str,
    dishes: Vec<DishJson<'a>>,
}

impl<'a> From<&'a MenuWithDishes> for MenuWithDishesJson<'a> {
    fn from(m: &'a MenuWithDishes) -> Self {
        MenuWithDishesJson {
            uuid: m.uuid,
            name: &m.name,
            dishes: m.dishes.iter().map(DishJson::from).collect(),
        }
    }
}

async fn list(State(state): State<AppState>, _: Principal) -> Response {
    match store::menus_with_dishes::get_all(&state.pool).await {
        Ok(menus) => {
            let wire: Vec<MenuWithDishesJson<'_>> =
                menus.iter().map(MenuWithDishesJson::from).collect();
            json_of(StatusCode::OK, &wire)
        }
        Err(e) => store_failed("menusWithDishesInfo", &e),
    }
}

/// `UUID.fromString(call.parameters["uuid"])`: **not** `toUUIDOrNull`. Every failure is an
/// `IllegalArgumentException`, which StatusPages answers with a 400 and the JVM's message as text
/// (masked `jvm-parse-text`). The query `uuid` wins over the path value, as everywhere.
async fn get_one(
    State(state): State<AppState>,
    _: Principal,
    LegacyParams(params): LegacyParams,
) -> Response {
    let uuid = match uuid_from_string(params.get("uuid").unwrap_or_default()) {
        Ok(u) => u,
        Err(e) => return text(StatusCode::BAD_REQUEST, e.0),
    };
    match store::menus_with_dishes::get_by_uuid(&state.pool, uuid).await {
        Ok(Some(menu)) => json_of(StatusCode::OK, &MenuWithDishesJson::from(&menu)),
        Ok(None) => not_found(),
        Err(e) => store_failed("menusWithDishesInfo", &e),
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/menusWithDishesInfo", get(list))
        .route("/menusWithDishesInfo/{uuid}", get(get_one))
}

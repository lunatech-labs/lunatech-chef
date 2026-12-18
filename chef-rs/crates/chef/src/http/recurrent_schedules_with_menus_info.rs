//! `routes/RecurrentSchedulesWithMenusInfo.kt`: rules with their menu, dishes and office, read only,
//! behind `authenticate` alone. The `office` filter is parsed in the handler without a `try`
//! (see `schedules_with_menus_info`).

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use super::auth::Principal;
use super::decode::{LegacyParams, uuid_from_string};
use super::errors::{json_of, not_found, store_failed, text};
use super::menus_with_dishes_info::MenuWithDishesJson;
use super::offices::OfficeJson;
use crate::AppState;
use crate::domain::recurrent_schedule::RecurrentScheduleWithMenuInfo;
use crate::store;

/// The wire shape (`RecurrentScheduleWithMenuInfo`: `uuid`, `menu`, `nextDate`, `office`,
/// `repetitionDays`).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RecurrentScheduleWithMenuInfoJson<'a> {
    uuid: Uuid,
    menu: MenuWithDishesJson<'a>,
    #[serde(serialize_with = "crate::domain::dates::ymd")]
    next_date: NaiveDate,
    office: OfficeJson<'a>,
    repetition_days: i32,
}

impl<'a> From<&'a RecurrentScheduleWithMenuInfo> for RecurrentScheduleWithMenuInfoJson<'a> {
    fn from(r: &'a RecurrentScheduleWithMenuInfo) -> Self {
        RecurrentScheduleWithMenuInfoJson {
            uuid: r.uuid,
            menu: MenuWithDishesJson::from(&r.menu),
            next_date: r.next_date,
            office: OfficeJson::from(&r.office),
            repetition_days: r.repetition_days,
        }
    }
}

/// `get { office parsed; getFiltered; 200 }`
async fn list(
    State(state): State<AppState>,
    _: Principal,
    LegacyParams(params): LegacyParams,
) -> Response {
    let office = match params.get("office").map(uuid_from_string).transpose() {
        Ok(u) => u,
        Err(e) => return text(StatusCode::BAD_REQUEST, e.0),
    };
    match store::recurrent_schedules_with_menu_info::get_filtered(&state.pool, office).await {
        Ok(rows) => {
            let wire: Vec<RecurrentScheduleWithMenuInfoJson<'_>> = rows
                .iter()
                .map(RecurrentScheduleWithMenuInfoJson::from)
                .collect();
            json_of(StatusCode::OK, &wire)
        }
        Err(e) => store_failed("recurrentSchedulesWithMenusInfo", &e),
    }
}

/// `get { UUID.fromString(parameters["uuid"]!!); getByUuid; 404 when none }`
async fn get_one(
    State(state): State<AppState>,
    _: Principal,
    LegacyParams(params): LegacyParams,
) -> Response {
    let uuid = match uuid_from_string(params.get("uuid").unwrap_or_default()) {
        Ok(u) => u,
        Err(e) => return text(StatusCode::BAD_REQUEST, e.0),
    };
    match store::recurrent_schedules_with_menu_info::get_by_uuid(&state.pool, uuid).await {
        Ok(Some(r)) => json_of(StatusCode::OK, &RecurrentScheduleWithMenuInfoJson::from(&r)),
        Ok(None) => not_found(),
        Err(e) => store_failed("recurrentSchedulesWithMenusInfo", &e),
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/recurrentSchedulesWithMenusInfo", get(list))
        .route("/recurrentSchedulesWithMenusInfo/{uuid}", get(get_one))
}

//! `routes/SchedulesWithMenusInfo.kt`: lunches with their menu, dishes and office, read only,
//! behind `authenticate` alone (any signed-in user): the `Principal` extractor. The filters are
//! parsed **in the handler, without a `try`**: a bad `fromdate` (`LocalDate.parse`, a
//! `DateTimeParseException`) or `office` (`UUID.fromString`, an `IllegalArgumentException`) is the
//! 400 text of StatusPages (D-1-11, masked `jvm-parse-text`).

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use super::auth::Principal;
use super::decode::{LegacyParams, local_date_parse, uuid_from_string};
use super::errors::{json_of, not_found, store_failed, text};
use super::menus_with_dishes_info::MenuWithDishesJson;
use super::offices::OfficeJson;
use crate::AppState;
use crate::domain::schedule::ScheduleWithMenuInfo;
use crate::store;

/// The wire shape (`ScheduleWithMenuInfo`: `uuid`, `menu`, `date`, `office`).
#[derive(Serialize)]
struct ScheduleWithMenuInfoJson<'a> {
    uuid: Uuid,
    menu: MenuWithDishesJson<'a>,
    #[serde(serialize_with = "crate::domain::dates::ymd")]
    date: NaiveDate,
    office: OfficeJson<'a>,
}

impl<'a> From<&'a ScheduleWithMenuInfo> for ScheduleWithMenuInfoJson<'a> {
    fn from(s: &'a ScheduleWithMenuInfo) -> Self {
        ScheduleWithMenuInfoJson {
            uuid: s.uuid,
            menu: MenuWithDishesJson::from(&s.menu),
            date: s.date,
            office: OfficeJson::from(&s.office),
        }
    }
}

/// `get { fromdate and office parsed (fromdate first); getFiltered; 200 }`
async fn list(
    State(state): State<AppState>,
    _: Principal,
    LegacyParams(params): LegacyParams,
) -> Response {
    let from = match params.get("fromdate").map(local_date_parse).transpose() {
        Ok(d) => d,
        Err(e) => return text(StatusCode::BAD_REQUEST, e.0),
    };
    let office = match params.get("office").map(uuid_from_string).transpose() {
        Ok(u) => u,
        Err(e) => return text(StatusCode::BAD_REQUEST, e.0),
    };
    match store::schedules_with_menu_info::get_filtered(&state.pool, from, office).await {
        Ok(rows) => {
            let wire: Vec<ScheduleWithMenuInfoJson<'_>> =
                rows.iter().map(ScheduleWithMenuInfoJson::from).collect();
            json_of(StatusCode::OK, &wire)
        }
        Err(e) => store_failed("schedulesWithMenusInfo", &e),
    }
}

/// `get { UUID.fromString(parameters["uuid"]!!); getByUuid; 404 when none }`: not
/// `toUUIDOrNull`: every failure is the 400 text of StatusPages.
async fn get_one(
    State(state): State<AppState>,
    _: Principal,
    LegacyParams(params): LegacyParams,
) -> Response {
    let uuid = match uuid_from_string(params.get("uuid").unwrap_or_default()) {
        Ok(u) => u,
        Err(e) => return text(StatusCode::BAD_REQUEST, e.0),
    };
    match store::schedules_with_menu_info::get_by_uuid(&state.pool, uuid).await {
        Ok(Some(s)) => json_of(StatusCode::OK, &ScheduleWithMenuInfoJson::from(&s)),
        Ok(None) => not_found(),
        Err(e) => store_failed("schedulesWithMenusInfo", &e),
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/schedulesWithMenusInfo", get(list))
        .route("/schedulesWithMenusInfo/{uuid}", get(get_one))
}

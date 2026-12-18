//! `routes/ExternalAttendancesWithScheduleInfo.kt`: the guest counts with their lunches, behind
//! `authenticate` alone. The filters are parsed in the handler without a `try`, `fromdate` first.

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
use super::errors::{json_of, store_failed, text};
use super::menus_with_dishes_info::MenuWithDishesJson;
use crate::AppState;
use crate::domain::attendance::ExternalAttendanceWithInfo;
use crate::store;

/// The wire shape (`ExternalAttendanceWithInfo`; `office` is the city).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExternalAttendanceWithInfoJson<'a> {
    uuid: Uuid,
    schedule_uuid: Uuid,
    menu: MenuWithDishesJson<'a>,
    #[serde(serialize_with = "crate::domain::dates::ymd")]
    date: NaiveDate,
    office: &'a str,
    attendances_count: i32,
}

impl<'a> From<&'a ExternalAttendanceWithInfo> for ExternalAttendanceWithInfoJson<'a> {
    fn from(a: &'a ExternalAttendanceWithInfo) -> Self {
        ExternalAttendanceWithInfoJson {
            uuid: a.uuid,
            schedule_uuid: a.schedule_uuid,
            menu: MenuWithDishesJson::from(&a.menu),
            date: a.date,
            office: &a.office,
            attendances_count: a.attendances_count,
        }
    }
}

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
    match store::external_attendances_with_schedule_info::get_all_from_date_and_office(
        &state.pool,
        from,
        office,
    )
    .await
    {
        Ok(rows) => {
            let wire: Vec<ExternalAttendanceWithInfoJson<'_>> = rows
                .iter()
                .map(ExternalAttendanceWithInfoJson::from)
                .collect();
            json_of(StatusCode::OK, &wire)
        }
        Err(e) => store_failed("externalAttendancesWithScheduleInfo", &e),
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/externalAttendancesWithScheduleInfo", get(list))
}

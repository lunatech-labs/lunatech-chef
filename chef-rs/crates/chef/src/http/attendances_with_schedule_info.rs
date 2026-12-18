//! `routes/AttendancesWithScheduleInfo.kt`: a user's attendances with their lunches, behind
//! `authenticate` alone and **with no check on whose attendances** (D-1-14, kept). The filters and
//! the path user are parsed in the handler **without a `try`**: `fromdate` first (`LocalDate.parse`),
//! then `office`, then the user (`UUID.fromString`), each failure the 400 text of StatusPages.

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
use crate::domain::attendance::AttendanceWithInfo;
use crate::store;

/// The wire shape (`AttendanceWithInfo`; `office` is the city).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AttendanceWithInfoJson<'a> {
    uuid: Uuid,
    user_uuid: Uuid,
    schedule_uuid: Uuid,
    menu: MenuWithDishesJson<'a>,
    #[serde(serialize_with = "crate::domain::dates::ymd")]
    date: NaiveDate,
    office: &'a str,
    is_attending: bool,
}

impl<'a> From<&'a AttendanceWithInfo> for AttendanceWithInfoJson<'a> {
    fn from(a: &'a AttendanceWithInfo) -> Self {
        AttendanceWithInfoJson {
            uuid: a.uuid,
            user_uuid: a.user_uuid,
            schedule_uuid: a.schedule_uuid,
            menu: MenuWithDishesJson::from(&a.menu),
            date: a.date,
            office: &a.office,
            is_attending: a.is_attending,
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
    let user = match uuid_from_string(params.get("useruuid").unwrap_or_default()) {
        Ok(u) => u,
        Err(e) => return text(StatusCode::BAD_REQUEST, e.0),
    };
    match store::attendances_with_schedule_info::get_by_user_uuid_filtered(
        &state.pool,
        user,
        from,
        office,
    )
    .await
    {
        Ok(rows) => {
            let wire: Vec<AttendanceWithInfoJson<'_>> =
                rows.iter().map(AttendanceWithInfoJson::from).collect();
            json_of(StatusCode::OK, &wire)
        }
        Err(e) => store_failed("attendancesWithScheduleInfo", &e),
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/attendancesWithScheduleInfo/{useruuid}", get(list))
}

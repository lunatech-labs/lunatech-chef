//! `routes/SchedulesWithAttendanceInfo.kt`: the lunches with who is joining, behind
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
use super::users::UserJson;
use crate::AppState;
use crate::domain::attendance::ScheduleWithAttendanceInfo;
use crate::store;

/// The wire shape (`ScheduleWithAttendanceInfo`: `office` is the city).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ScheduleWithAttendanceInfoJson<'a> {
    uuid: Uuid,
    menu_name: &'a str,
    attendants: Vec<UserJson<'a>>,
    #[serde(serialize_with = "crate::domain::dates::ymd")]
    date: NaiveDate,
    office: &'a str,
}

impl<'a> From<&'a ScheduleWithAttendanceInfo> for ScheduleWithAttendanceInfoJson<'a> {
    fn from(s: &'a ScheduleWithAttendanceInfo) -> Self {
        ScheduleWithAttendanceInfoJson {
            uuid: s.uuid,
            menu_name: &s.menu_name,
            attendants: s.attendants.iter().map(UserJson::from).collect(),
            date: s.date,
            office: &s.office,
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
    match store::schedules_with_attendance_info::get_filtered(&state.pool, from, office).await {
        Ok(rows) => {
            let wire: Vec<ScheduleWithAttendanceInfoJson<'_>> = rows
                .iter()
                .map(ScheduleWithAttendanceInfoJson::from)
                .collect();
            json_of(StatusCode::OK, &wire)
        }
        Err(e) => store_failed("schedulesWithAttendanceInfo", &e),
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/schedulesWithAttendanceInfo", get(list))
}

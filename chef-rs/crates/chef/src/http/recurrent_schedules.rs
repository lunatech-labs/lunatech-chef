//! `routes/RecurrentSchedules.kt`: the five rule routes, behind `adminOnlyWrites`: no enrolment, no
//! guest row, no transaction. `POST` and `PUT` answer their failures as text.

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use super::auth::AdminOnlyWrites;
use super::body::receive_request;
use super::decode::{LegacyParams, uuid_param};
use super::errors::{empty, invalid_uuid, json_of, not_found, store_failed, text};
use super::requests::{new_recurrent_schedule, updated_recurrent_schedule};
use crate::AppState;
use crate::domain::recurrent_schedule::RecurrentSchedule;
use crate::store;

/// The wire shape of a rule (`domain/RecurrentSchedule.kt`, `isDeleted` last).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RecurrentScheduleJson {
    uuid: Uuid,
    menu_uuid: Uuid,
    office_uuid: Uuid,
    repetition_days: i32,
    #[serde(serialize_with = "crate::domain::dates::ymd")]
    next_date: NaiveDate,
    is_deleted: bool,
}

impl From<&RecurrentSchedule> for RecurrentScheduleJson {
    fn from(r: &RecurrentSchedule) -> Self {
        RecurrentScheduleJson {
            uuid: r.uuid,
            menu_uuid: r.menu_uuid,
            office_uuid: r.office_uuid,
            repetition_days: r.repetition_days,
            next_date: r.next_date,
            is_deleted: r.is_deleted,
        }
    }
}

/// `get { call.respond(OK, recurrentSchedulesService.getAll()) }`
async fn list(State(state): State<AppState>, _: AdminOnlyWrites) -> Response {
    match store::recurrent_schedules::get_all(&state.pool).await {
        Ok(rows) => {
            let wire: Vec<RecurrentScheduleJson> =
                rows.iter().map(RecurrentScheduleJson::from).collect();
            json_of(StatusCode::OK, &wire)
        }
        Err(e) => store_failed("recurrentschedules", &e),
    }
}

/// `post { try { receive; insert; 201 when 1 row, else 500 } catch (Exception) { 400 text } }`
async fn create(
    State(state): State<AppState>,
    _: AdminOnlyWrites,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let rejected = |message: String| {
        tracing::error!("Error adding new RecurrentSchedule");
        text(StatusCode::BAD_REQUEST, message)
    };
    let new = match receive_request(&headers, &body).and_then(|j| new_recurrent_schedule(&j)) {
        Ok(n) => n,
        Err(e) => return rejected(e.message()),
    };
    match store::recurrent_schedules::insert(&state.pool, Uuid::new_v4(), &new).await {
        Ok(1) => empty(StatusCode::CREATED),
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
    match store::recurrent_schedules::get_by_uuid(&state.pool, uuid).await {
        Ok(Some(r)) => json_of(StatusCode::OK, &RecurrentScheduleJson::from(&r)),
        Ok(None) => not_found(),
        Err(e) => store_failed("recurrentschedules", &e),
    }
}

/// `put { try { uuid; receive; update; 200 or 500 } catch (Exception) { 400 text } }`
async fn update(
    State(state): State<AppState>,
    _: AdminOnlyWrites,
    LegacyParams(params): LegacyParams,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let rejected = |message: String| {
        tracing::error!("Error updating a RecurrentSchedule");
        text(StatusCode::BAD_REQUEST, message)
    };
    let Some(uuid) = uuid_param(&params) else {
        return invalid_uuid();
    };
    let updated =
        match receive_request(&headers, &body).and_then(|j| updated_recurrent_schedule(&j)) {
            Ok(u) => u,
            Err(e) => return rejected(e.message()),
        };
    match store::recurrent_schedules::update(&state.pool, uuid, &updated).await {
        Ok(1) => empty(StatusCode::OK),
        Ok(_) => empty(StatusCode::INTERNAL_SERVER_ERROR),
        Err(e) => rejected(e.to_string()),
    }
}

/// `delete { toUUIDOrNull; delete; 200 or 500 }`, no `try`.
async fn remove(
    State(state): State<AppState>,
    _: AdminOnlyWrites,
    LegacyParams(params): LegacyParams,
) -> Response {
    let Some(uuid) = uuid_param(&params) else {
        return invalid_uuid();
    };
    match store::recurrent_schedules::delete(&state.pool, uuid).await {
        Ok(1) => empty(StatusCode::OK),
        Ok(_) => empty(StatusCode::INTERNAL_SERVER_ERROR),
        Err(e) => store_failed("recurrentschedules", &e),
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/recurrentschedules", get(list).post(create))
        .route(
            "/recurrentschedules/{uuid}",
            get(get_one).put(update).delete(remove),
        )
}

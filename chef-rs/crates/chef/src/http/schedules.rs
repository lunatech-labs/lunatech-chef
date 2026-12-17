//! `routes/Schedules.kt`: the five lunch routes, behind `adminOnlyWrites`. `POST` and `PUT` answer
//! their failures as text (the exception message); `DELETE` has no `try`.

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
use super::requests::{new_schedule, updated_schedule};
use crate::AppState;
use crate::domain::schedule::Schedule;
use crate::store;

/// The wire shape of a lunch (`domain/Schedule.kt`, `isDeleted` last, the date as `[y, m, d]`).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ScheduleJson {
    uuid: Uuid,
    menu_uuid: Uuid,
    #[serde(serialize_with = "crate::domain::dates::ymd")]
    date: NaiveDate,
    office_uuid: Uuid,
    is_deleted: bool,
}

impl From<&Schedule> for ScheduleJson {
    fn from(s: &Schedule) -> Self {
        ScheduleJson {
            uuid: s.uuid,
            menu_uuid: s.menu_uuid,
            date: s.date,
            office_uuid: s.office_uuid,
            is_deleted: s.is_deleted,
        }
    }
}

/// `get { call.respond(OK, schedulesService.getAll()) }`
async fn list(State(state): State<AppState>, _: AdminOnlyWrites) -> Response {
    match store::schedules::get_all(&state.pool).await {
        Ok(rows) => {
            let wire: Vec<ScheduleJson> = rows.iter().map(ScheduleJson::from).collect();
            json_of(StatusCode::OK, &wire)
        }
        Err(e) => store_failed("schedules", &e),
    }
}

/// `post { try { receive; insert; when 1 row: every user's attendance, then the guest row; 201
/// when the guest insert answered > 0, else 500 } catch (Exception) { 400 text } }`: **three
/// separate writes, no transaction** (D-1-13), so a failure after the lunch leaves it written.
async fn create(
    State(state): State<AppState>,
    _: AdminOnlyWrites,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let rejected = |message: String| {
        tracing::error!("Error adding new Schedule");
        text(StatusCode::BAD_REQUEST, message)
    };
    let new = match receive_request(&headers, &body).and_then(|j| new_schedule(&j)) {
        Ok(n) => n,
        Err(e) => return rejected(e.message()),
    };
    let uuid = Uuid::new_v4();
    match store::schedules::insert(&state.pool, uuid, &new).await {
        Ok(1) => {}
        Ok(_) => return empty(StatusCode::INTERNAL_SERVER_ERROR),
        Err(e) => return rejected(e.to_string()),
    }
    if let Err(e) = store::schedules::insert_attendance_all_users(&state.pool, uuid, None).await {
        return rejected(e.to_string());
    }
    match store::schedules::insert_external_attendance(&state.pool, uuid).await {
        Ok(n) if n > 0 => empty(StatusCode::CREATED),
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
    match store::schedules::get_by_uuid(&state.pool, uuid).await {
        Ok(Some(s)) => json_of(StatusCode::OK, &ScheduleJson::from(&s)),
        Ok(None) => not_found(),
        Err(e) => store_failed("schedules", &e),
    }
}

/// `put { try { uuid; receive; update; 200 or 500 } catch (Exception) { 400 text } }`: the uuid
/// is checked **before** the body (and its 400 is text inside the `try`'s own `return@put`).
async fn update(
    State(state): State<AppState>,
    _: AdminOnlyWrites,
    LegacyParams(params): LegacyParams,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let rejected = |message: String| {
        tracing::error!("Error updating a Schedule");
        text(StatusCode::BAD_REQUEST, message)
    };
    let Some(uuid) = uuid_param(&params) else {
        return invalid_uuid();
    };
    let updated = match receive_request(&headers, &body).and_then(|j| updated_schedule(&j)) {
        Ok(u) => u,
        Err(e) => return rejected(e.message()),
    };
    match store::schedules::update(&state.pool, uuid, &updated).await {
        Ok(1) => empty(StatusCode::OK),
        Ok(_) => empty(StatusCode::INTERNAL_SERVER_ERROR),
        Err(e) => rejected(e.to_string()),
    }
}

/// `delete { toUUIDOrNull; delete (one transaction); 200 or 500 }`, no `try`.
async fn remove(
    State(state): State<AppState>,
    _: AdminOnlyWrites,
    LegacyParams(params): LegacyParams,
) -> Response {
    let Some(uuid) = uuid_param(&params) else {
        return invalid_uuid();
    };
    match store::schedules::delete(&state.pool, uuid).await {
        Ok(1) => empty(StatusCode::OK),
        Ok(_) => empty(StatusCode::INTERNAL_SERVER_ERROR),
        Err(e) => store_failed("schedules", &e),
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/schedules", get(list).post(create))
        .route("/schedules/{uuid}", get(get_one).put(update).delete(remove))
}

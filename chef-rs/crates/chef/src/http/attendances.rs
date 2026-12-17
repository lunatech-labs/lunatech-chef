//! `routes/Attendances.kt`: `POST /attendances` and `PUT /attendances/{uuid}`, behind
//! `authenticate` alone: the legacy checks "own attendance or admin" **inside** each handler, after
//! other things, so the `Principal` extractor is used and the order is the route's own:
//!
//! - `POST`: the body first (a bad one is a 400 text whoever asks), then ownership of the
//!   attendance's user (403), then the insert;
//! - `PUT`: the uuid (400 text), the attendance by uuid (404, deleted or not), ownership of **its**
//!   user (403), then the body.

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{post, put};
use uuid::Uuid;

use super::auth::{Principal, forbidden, may_manage_user};
use super::body::receive_request;
use super::decode::{LegacyParams, uuid_param};
use super::errors::{empty, invalid_uuid, not_found, text};
use super::requests::{new_attendance, updated_attendance};
use crate::AppState;
use crate::store;

/// `post { try { receive; mayManageUser(userUuid) else 403; insert; 201 or 500 } catch (Exception)
/// { 400 text } }`: a new row every time (no unique key).
async fn create(
    State(state): State<AppState>,
    principal: Principal,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let rejected = |message: String| {
        tracing::error!("Error creating a new Attendance");
        text(StatusCode::BAD_REQUEST, message)
    };
    let new = match receive_request(&headers, &body).and_then(|j| new_attendance(&j)) {
        Ok(n) => n,
        Err(e) => return rejected(e.message()),
    };
    if !may_manage_user(&principal, new.user_uuid) {
        return forbidden();
    }
    match store::attendances::insert(&state.pool, Uuid::new_v4(), &new).await {
        Ok(1) => empty(StatusCode::CREATED),
        Ok(_) => empty(StatusCode::INTERNAL_SERVER_ERROR),
        Err(e) => rejected(e.to_string()),
    }
}

/// `put { try { uuid; getByUuid ?: 404; mayManageUser(attendance.userUuid) else 403; receive;
/// update; 200 or 500 } catch (Exception) { 400 text } }`
async fn update(
    State(state): State<AppState>,
    principal: Principal,
    LegacyParams(params): LegacyParams,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let rejected = |message: String| {
        tracing::error!("Error updating an attendance");
        text(StatusCode::BAD_REQUEST, message)
    };
    let Some(uuid) = uuid_param(&params) else {
        return invalid_uuid();
    };
    let attendance = match store::attendances::get_by_uuid(&state.pool, uuid).await {
        Ok(Some(a)) => a,
        Ok(None) => return not_found(),
        Err(e) => return rejected(e.to_string()),
    };
    if !may_manage_user(&principal, attendance.user_uuid) {
        return forbidden();
    }
    let updated = match receive_request(&headers, &body).and_then(|j| updated_attendance(&j)) {
        Ok(u) => u,
        Err(e) => return rejected(e.message()),
    };
    match store::attendances::update(&state.pool, uuid, updated.is_attending).await {
        Ok(1) => empty(StatusCode::OK),
        Ok(_) => empty(StatusCode::INTERNAL_SERVER_ERROR),
        Err(e) => rejected(e.to_string()),
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/attendances", post(create))
        .route("/attendances/{uuid}", put(update))
}

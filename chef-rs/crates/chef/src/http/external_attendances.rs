//! `routes/ExternalAttendances.kt`: `PUT /externalAttendances/{uuid}`, behind `authenticate`
//! alone and **with no check at all**: any signed-in user sets any lunch's guest count (D-1-14,
//! kept).

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::put;

use super::auth::Principal;
use super::body::receive_request;
use super::decode::{LegacyParams, uuid_param};
use super::errors::{empty, invalid_uuid, text};
use super::requests::updated_external_attendance;
use crate::AppState;
use crate::store;

/// `put { try { uuid; receive; update; 200 or 500 } catch (Exception) { 400 text } }`: the uuid
/// is checked before the body; a count out of the column's 16 bits is the database's error.
async fn update(
    State(state): State<AppState>,
    _: Principal,
    LegacyParams(params): LegacyParams,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let rejected = |message: String| {
        tracing::error!("Error updating an external attendance");
        text(StatusCode::BAD_REQUEST, message)
    };
    let Some(uuid) = uuid_param(&params) else {
        return invalid_uuid();
    };
    let updated =
        match receive_request(&headers, &body).and_then(|j| updated_external_attendance(&j)) {
            Ok(u) => u,
            Err(e) => return rejected(e.message()),
        };
    match store::external_attendances::update(&state.pool, uuid, updated.attendances_count).await {
        Ok(1) => empty(StatusCode::OK),
        Ok(_) => empty(StatusCode::INTERNAL_SERVER_ERROR),
        Err(e) => rejected(e.to_string()),
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/externalAttendances/{uuid}", put(update))
}

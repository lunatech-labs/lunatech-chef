//! `routes/Offices.kt`: the five office routes, behind `adminOnlyWrites` (`Application.kt:243`).
//!
//! The pattern the next units copy: `State`, the authorisation extractor, `LegacyParams`,
//! `HeaderMap` and the raw `Bytes` **last** (so 401 and 403 come before any body reading, then the
//! uuid 400, then the body gate); decoding by the shared legacy-compatible helpers, never axum's
//! `Json`, `Path` or `Query`; storage through `store` only.

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use serde::Serialize;
use uuid::Uuid;

use super::auth::AdminOnlyWrites;
use super::body::receive_request;
use super::decode::{LegacyParams, uuid_param};
use super::errors::{empty, invalid_uuid, json_of, not_found, store_failed, text};
use super::requests::{new_office, updated_office};
use crate::AppState;
use crate::domain::office::Office;
use crate::store;

/// The wire shape of an office: `domain/Office.kt`, in this field order (`serde_json` keeps no
/// insertion order, so a derived struct is what fixes it).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OfficeJson<'a> {
    uuid: Uuid,
    city: &'a str,
    country: &'a str,
    is_deleted: bool,
}

impl<'a> From<&'a Office> for OfficeJson<'a> {
    fn from(o: &'a Office) -> Self {
        OfficeJson {
            uuid: o.uuid,
            city: &o.city,
            country: &o.country,
            is_deleted: o.is_deleted,
        }
    }
}

/// `get { call.respond(OK, officesService.getAll()) }`
async fn list(State(state): State<AppState>, _: AdminOnlyWrites) -> Response {
    match store::offices::get_all(&state.pool).await {
        Ok(offices) => {
            let wire: Vec<OfficeJson<'_>> = offices.iter().map(OfficeJson::from).collect();
            json_of(StatusCode::OK, &wire)
        }
        Err(e) => store_failed("offices", &e),
    }
}

/// `post { try { receive; insert; 201 } catch (Exception) { 400 with the exception } }`: every
/// failure, the body gate and the database included, is a 400 whose JSON body is the serialised
/// exception (D-1-11; `parity.md` compares only the status, the type and that a body is there).
async fn create(
    State(state): State<AppState>,
    _: AdminOnlyWrites,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let rejected = |message: String| {
        tracing::error!("Error creating a new Office");
        json_of(
            StatusCode::BAD_REQUEST,
            &serde_json::json!({ "message": message }),
        )
    };
    let new = match receive_request(&headers, &body).and_then(|j| new_office(&j)) {
        Ok(n) => n,
        Err(e) => return rejected(e.message()),
    };
    let office = Office {
        uuid: Uuid::new_v4(),
        city: new.city,
        country: new.country,
        is_deleted: false,
    };
    match store::offices::insert(&state.pool, &office).await {
        Ok(1) => empty(StatusCode::CREATED),
        // the count check of the legacy (`if (inserted == 1) Created else InternalServerError`)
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
    match store::offices::get_by_uuid(&state.pool, uuid).await {
        Ok(Some(office)) => json_of(StatusCode::OK, &OfficeJson::from(&office)),
        Ok(None) => not_found(),
        Err(e) => store_failed("offices", &e),
    }
}

/// `put { try { uuid (400 "Invalid UUID"); receive; update; 200 or 500 } catch (Exception) { 400
/// with the message as text } }`: the uuid is checked **before** the body.
async fn update(
    State(state): State<AppState>,
    _: AdminOnlyWrites,
    LegacyParams(params): LegacyParams,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let rejected = |message: String| {
        tracing::error!("Error updating an office");
        text(StatusCode::BAD_REQUEST, message)
    };
    let Some(uuid) = uuid_param(&params) else {
        return invalid_uuid();
    };
    let updated = match receive_request(&headers, &body).and_then(|j| updated_office(&j)) {
        Ok(u) => u,
        Err(e) => return rejected(e.message()),
    };
    match store::offices::update(&state.pool, uuid, &updated).await {
        Ok(1) => empty(StatusCode::OK),
        Ok(_) => empty(StatusCode::INTERNAL_SERVER_ERROR),
        Err(e) => rejected(e.to_string()),
    }
}

/// `delete { toUUIDOrNull; delete (one transaction, the cascade first); 200 or 500 }`
async fn remove(
    State(state): State<AppState>,
    _: AdminOnlyWrites,
    LegacyParams(params): LegacyParams,
) -> Response {
    let Some(uuid) = uuid_param(&params) else {
        return invalid_uuid();
    };
    match store::offices::delete(&state.pool, uuid, state.clock.today()).await {
        Ok(1) => empty(StatusCode::OK),
        Ok(_) => empty(StatusCode::INTERNAL_SERVER_ERROR),
        Err(e) => store_failed("offices", &e),
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/offices", get(list).post(create))
        .route("/offices/{uuid}", get(get_one).put(update).delete(remove))
}

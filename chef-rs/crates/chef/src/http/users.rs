//! `routes/Users.kt`: the five user routes, behind `authenticate` only: the legacy checks admin or
//! "own profile" **inside** each handler, so the `Principal` extractor is used and the order of the
//! checks is the route's own (see each handler).

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use serde::Serialize;
use uuid::Uuid;

use super::auth::{Principal, forbidden, may_manage_user, require_admin};
use super::body::receive_request;
use super::decode::{LegacyParams, uuid_param};
use super::errors::{empty, invalid_uuid, json_of, not_found, store_failed, text};
use super::requests::{new_user, updated_user};
use crate::AppState;
use crate::domain::user::User;
use crate::store;

/// The wire shape of a user (`domain/User.kt`, in its field order).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UserJson<'a> {
    uuid: Uuid,
    name: &'a str,
    email_address: &'a str,
    office_uuid: Option<Uuid>,
    opt_out_lunches: bool,
    is_inactive: bool,
    is_deleted: bool,
}

impl<'a> From<&'a User> for UserJson<'a> {
    fn from(u: &'a User) -> Self {
        UserJson {
            uuid: u.uuid,
            name: &u.name,
            email_address: &u.email_address,
            office_uuid: u.office_uuid,
            opt_out_lunches: u.opt_out_lunches,
            is_inactive: u.is_inactive,
            is_deleted: u.is_deleted,
        }
    }
}

/// `get { if (!call.isAdmin) return forbidden; respond(OK, getAll()) }`
async fn list(State(state): State<AppState>, principal: Principal) -> Response {
    if let Err(refused) = require_admin(&principal) {
        return refused;
    }
    match store::users::get_all(&state.pool).await {
        Ok(users) => {
            let wire: Vec<UserJson<'_>> = users.iter().map(UserJson::from).collect();
            json_of(StatusCode::OK, &wire)
        }
        Err(e) => store_failed("users", &e),
    }
}

/// `post { if (!isAdmin) return forbidden; try { receive; insert; 201 or 500 } catch (Exception) {
/// 400 with the message as text } }`: the 403 comes **before** the body is read.
async fn create(
    State(state): State<AppState>,
    principal: Principal,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Err(refused) = require_admin(&principal) {
        return refused;
    }
    let rejected = |message: String| {
        tracing::error!("Error creating a new User");
        text(StatusCode::BAD_REQUEST, message)
    };
    let new = match receive_request(&headers, &body).and_then(|j| new_user(&j)) {
        Ok(n) => n,
        Err(e) => return rejected(e.message()),
    };
    let user = User::from_new(Uuid::new_v4(), new);
    match store::users::insert(&state.pool, &user).await {
        Ok(1) => empty(StatusCode::CREATED),
        // the count check of the legacy: unreachable (an insert is one row or an exception)
        Ok(_) => empty(StatusCode::INTERNAL_SERVER_ERROR),
        Err(e) => rejected(e.to_string()),
    }
}

/// `get { uuid (400 "Invalid UUID"); if (!mayManageUser(uuid)) return forbidden; getByUuid; 404 }`
async fn get_one(
    State(state): State<AppState>,
    principal: Principal,
    LegacyParams(params): LegacyParams,
) -> Response {
    let Some(uuid) = uuid_param(&params) else {
        return invalid_uuid();
    };
    if !may_manage_user(&principal, uuid) {
        return forbidden();
    }
    match store::users::get_by_uuid(&state.pool, uuid).await {
        Ok(Some(user)) => json_of(StatusCode::OK, &UserJson::from(&user)),
        Ok(None) => not_found(),
        Err(e) => store_failed("users", &e),
    }
}

/// `put { try { uuid (400); if (!mayManageUser) return forbidden (403 text); receive; update; 200 or
/// 500 } catch (Exception) { 400 with the message as text } }`: the uuid, then the ownership, then
/// the body.
async fn update(
    State(state): State<AppState>,
    principal: Principal,
    LegacyParams(params): LegacyParams,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let rejected = |message: String| {
        tracing::error!("Error updating an User");
        text(StatusCode::BAD_REQUEST, message)
    };
    let Some(uuid) = uuid_param(&params) else {
        return invalid_uuid();
    };
    if !may_manage_user(&principal, uuid) {
        return forbidden();
    }
    let updated = match receive_request(&headers, &body).and_then(|j| updated_user(&j)) {
        Ok(u) => u,
        Err(e) => return rejected(e.message()),
    };
    match store::users::update(&state.pool, uuid, &updated).await {
        Ok(1) => empty(StatusCode::OK),
        Ok(_) => empty(StatusCode::INTERNAL_SERVER_ERROR),
        Err(e) => rejected(e.to_string()),
    }
}

/// `delete { uuid (400); if (!isAdmin) return forbidden; delete (one transaction); 200 or 500 }`
async fn remove(
    State(state): State<AppState>,
    principal: Principal,
    LegacyParams(params): LegacyParams,
) -> Response {
    let Some(uuid) = uuid_param(&params) else {
        return invalid_uuid();
    };
    if let Err(refused) = require_admin(&principal) {
        return refused;
    }
    match store::users::delete(&state.pool, uuid).await {
        Ok(1) => empty(StatusCode::OK),
        Ok(_) => empty(StatusCode::INTERNAL_SERVER_ERROR),
        Err(e) => store_failed("users", &e),
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users", get(list).post(create))
        .route("/users/{uuid}", get(get_one).put(update).delete(remove))
}

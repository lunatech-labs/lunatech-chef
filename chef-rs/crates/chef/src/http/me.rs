//! `routes/Me.kt`: the caller's profile, provisioning the user on first sight. Behind
//! `authenticate` only (the `Principal` extractor).

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::get;
use serde::Serialize;
use uuid::Uuid;

use super::auth::Principal;
use super::errors::{json_of, store_failed};
use crate::AppState;
use crate::domain::user::User;
use crate::store;

/// The wire shape of `UserProfile` (`Me.kt:14-35`): `officeUuid` is the uuid's text or `""`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UserProfileJson<'a> {
    is_admin: bool,
    uuid: Uuid,
    name: &'a str,
    email_address: &'a str,
    office_uuid: String,
    opt_out_lunches: bool,
}

fn profile(user: &User, is_admin: bool) -> UserProfileJson<'_> {
    UserProfileJson {
        is_admin,
        uuid: user.uuid,
        name: &user.name,
        email_address: &user.email_address,
        office_uuid: user.office_uuid.map(|u| u.to_string()).unwrap_or_default(),
        opt_out_lunches: user.opt_out_lunches,
    }
}

/// `get { principal.user ?: usersService.provision(principal.email); respond(OK, profile) }`:
/// the stored user (a deleted one too, D-1-17), else the first login. No `try`: a failure is an
/// exception no handler catches, a 500 with the message as text.
async fn me(State(state): State<AppState>, principal: Principal) -> Response {
    let user = match principal.user {
        Some(user) => user,
        None => {
            match store::users::provision(&state.pool, &principal.email, state.clock.today()).await
            {
                Ok(user) => user,
                Err(e) => return store_failed("me", &e),
            }
        }
    };
    json_of(StatusCode::OK, &profile(&user, principal.is_admin))
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/me", get(me))
}

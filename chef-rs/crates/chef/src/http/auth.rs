//! Authentication and authorisation extractors: Ktor's `authenticate("keycloak")` with
//! `adminOnly` / `adminOnlyWrites` (`auth/KeycloakAuth.kt`, `auth/AdminAuthorization.kt`).
//!
//! Outcomes, as the legacy answers them:
//! - no or unreadable credentials, rejected token or claims: 401 `Token is not valid or has expired`;
//! - JWK provider failure: 500 `Failed to resolve a JWT signing key from the JWK provider`
//!   (Ktor rethrows it as an IOException that StatusPages does not handle);
//! - a database failure while looking up the user: 401 with no body (Ktor's `validate` swallows
//!   the error and answers a bare `UnauthorizedResponse`; decider, 2026-12-15);
//! - an authenticated non-admin on an admin route: 403 `Administrator rights required`.

use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::{Method, StatusCode, header};
use axum::response::Response;
use tracing::warn;
use uuid::Uuid;

use super::errors::{empty, text};
use crate::AppState;
use crate::domain::auth::{PROVIDER_FAILED_TEXT, UNAUTHORIZED_TEXT, VerifyError, identity};
use crate::domain::user::User;
use crate::store;

/// The authenticated caller (`ChefPrincipal`). `user` is `None` until `GET /me` provisions it.
#[derive(Debug, Clone)]
pub struct Principal {
    pub email: String,
    pub is_admin: bool,
    pub user: Option<User>,
}

pub fn unauthorized() -> Response {
    text(StatusCode::UNAUTHORIZED, UNAUTHORIZED_TEXT)
}

/// `respondForbidden()` (`AdminAuthorization.kt:27`).
pub fn forbidden() -> Response {
    text(StatusCode::FORBIDDEN, "Administrator rights required")
}

/// `if (!call.isAdmin) return respondForbidden()` at the point where the legacy route makes it
/// (inside the handler, after whatever the route checks first: the order is the route's own).
pub fn require_admin(principal: &Principal) -> Result<(), Response> {
    if principal.is_admin {
        Ok(())
    } else {
        Err(forbidden())
    }
}

/// `mayManageUser`: the caller's own user, or an admin. Fails closed without a user
/// (`AdminAuthorization.kt:25`).
pub fn may_manage_user(principal: &Principal, user_uuid: Uuid) -> bool {
    principal.is_admin || principal.user.as_ref().is_some_and(|u| u.uuid == user_uuid)
}

const TOKEN68: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~+/";

/// Ktor `parseAuthorizationHeader` + `JWTAuthSchemes`: `<spaces>scheme<spaces>token68`, the scheme
/// compared without case to `bearer`, the token `[A-Za-z0-9-._~+/]+=*` up to the end.
pub fn bearer_token(value: &str) -> Option<&str> {
    let rest = value.trim_start_matches(' ');
    let (scheme, rest) = rest.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let token = rest.trim_start_matches(' ');
    let body = token.trim_end_matches('=');
    if body.is_empty() || !body.chars().all(|c| TOKEN68.contains(c)) {
        return None;
    }
    Some(token)
}

impl FromRequestParts<AppState> for Principal {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Principal, Response> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(bearer_token)
            .ok_or_else(unauthorized)?;
        let now = state.clock.now().timestamp();
        let claims = match state.verifier.verify(token, now).await {
            Ok(c) => c,
            Err(VerifyError::Rejected) => return Err(unauthorized()),
            Err(VerifyError::Errored) => return Err(empty(StatusCode::UNAUTHORIZED)),
            Err(VerifyError::ProviderFailed) => {
                return Err(text(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    PROVIDER_FAILED_TEXT,
                ));
            }
        };
        let (email, is_admin) = identity(&claims).ok_or_else(unauthorized)?;
        let user = store::users::by_email(&state.pool, &email)
            .await
            .map_err(|_| {
                // The response stays the legacy's empty 401; a fixed label is logged: the database
                // message could hold the email.
                warn!("user lookup failed during authentication");
                empty(StatusCode::UNAUTHORIZED)
            })?;
        Ok(Principal {
            email,
            is_admin,
            user,
        })
    }
}

/// `adminOnly { }`: authenticated (401 first), then admin (403).
pub struct AdminOnly(pub Principal);

impl FromRequestParts<AppState> for AdminOnly {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<AdminOnly, Response> {
        let p = Principal::from_request_parts(parts, state).await?;
        if p.is_admin {
            Ok(AdminOnly(p))
        } else {
            Err(forbidden())
        }
    }
}

/// `adminOnlyWrites { }`: any authenticated caller for GET, admin for every other method.
pub struct AdminOnlyWrites(pub Principal);

impl FromRequestParts<AppState> for AdminOnlyWrites {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<AdminOnlyWrites, Response> {
        let p = Principal::from_request_parts(parts, state).await?;
        if parts.method == Method::GET || p.is_admin {
            Ok(AdminOnlyWrites(p))
        } else {
            Err(forbidden())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearer_grammar() {
        assert_eq!(
            bearer_token("Bearer abc.def-ghi_jkl"),
            Some("abc.def-ghi_jkl")
        );
        assert_eq!(bearer_token("bearer abc"), Some("abc"));
        assert_eq!(bearer_token("BEARER abc"), Some("abc"));
        assert_eq!(bearer_token("  Bearer   abc=="), Some("abc=="));
        assert_eq!(bearer_token("Bearer\tabc"), None);
        assert_eq!(bearer_token("Bearer abc def"), None);
        assert_eq!(bearer_token("Bearer ab,c"), None);
        assert_eq!(bearer_token("Bearer a=b"), None);
        assert_eq!(bearer_token("Bearer "), None);
        assert_eq!(bearer_token("Basic abc"), None);
        assert_eq!(bearer_token("Bearer"), None);
    }

    #[test]
    fn manage_user_fails_closed() {
        let id = Uuid::nil();
        let anon = Principal {
            email: "a".into(),
            is_admin: false,
            user: None,
        };
        assert!(!may_manage_user(&anon, id));
        let admin = Principal {
            email: "a".into(),
            is_admin: true,
            user: None,
        };
        assert!(may_manage_user(&admin, id));
    }
}

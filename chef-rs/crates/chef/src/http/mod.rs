//! HTTP layer: handlers and middleware. The router itself is assembled in `lib.rs` (lead-owned).

pub mod auth;
pub mod body;
pub mod cors;
pub mod decode;
pub mod edge;
pub mod errors;
pub mod health;
pub mod json;
pub mod offices;
pub mod readers;
pub mod requests;

use axum::Router;

use crate::AppState;

/// The production routes of every unit built so far (`app` registers them; `app_with_routes`
/// takes only the extra routes of a test). A unit adds one `merge` line here.
pub fn routes() -> Router<AppState> {
    Router::new().merge(offices::routes())
}

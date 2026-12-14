//! Lunatech Chef service (Rust target, ADR-002). `app(state)` builds the router; `main.rs` wires
//! it to the environment. The lead owns this file: a unit registers its routes here and changes
//! nothing else.

pub mod config;
pub mod domain;
pub mod http;
pub mod integrations;
pub mod jobs;
pub mod store;

use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::middleware;
use axum::routing::get;
use sqlx::PgPool;
use tower_http::services::{ServeDir, ServeFile};

use crate::domain::clock::Clock;

/// Everything a request handler may need. Cheap to clone.
#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub clock: Arc<dyn Clock>,
    /// Built frontend served as the single-page application. Default `frontend/build`, relative
    /// to the working directory, like the legacy (`Application.kt:226,256`).
    pub static_root: PathBuf,
}

impl AppState {
    pub fn new(pool: PgPool, clock: Arc<dyn Clock>) -> AppState {
        AppState {
            pool,
            clock,
            static_root: PathBuf::from("frontend/build"),
        }
    }
}

/// The whole HTTP application.
pub fn app(state: AppState) -> Router {
    let index = state.static_root.join("index.html");
    // SPA (A-19): `GET /` is the index; any other unknown path serves a static file or the index,
    // with 200 (Ktor `singlePageApplication { react(...) }`).
    let spa = ServeDir::new(&state.static_root).fallback(ServeFile::new(&index));

    Router::new()
        .route("/health-check", get(http::health::health_check))
        .route_service("/", ServeFile::new(&index))
        .fallback_service(spa)
        .layer(middleware::from_fn(http::cors::cors))
        .with_state(state)
}

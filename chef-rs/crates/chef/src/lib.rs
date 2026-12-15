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

use crate::config::Config;
use crate::domain::auth::TokenVerifier;
use crate::domain::clock::Clock;
use crate::integrations::keycloak::KeycloakVerifier;

/// Everything a request handler may need. Cheap to clone. Later units add their trait objects
/// (`Arc<dyn TokenVerifier>` in U-00c, `Mailer`, `SlackApi`) as named fields, set in `new` from
/// `config`, and replaceable in tests by assigning the field.
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub pool: PgPool,
    pub clock: Arc<dyn Clock>,
    /// Keycloak token verification (U-00c). Tests replace it with a verifier on a fake JWKS.
    pub verifier: Arc<dyn TokenVerifier>,
    /// Built frontend served as the single-page application. Default `frontend/build`, relative
    /// to the working directory, like the legacy (`Application.kt:226,256`). The production
    /// working directory is decided in step 4 (packaging and deploy).
    pub static_root: PathBuf,
}

impl AppState {
    pub fn new(config: Config, pool: PgPool, clock: Arc<dyn Clock>) -> AppState {
        let verifier: Arc<dyn TokenVerifier> = Arc::new(KeycloakVerifier::new(
            &config.jwt.jwk_provider,
            &config.jwt.issuer,
            &config.jwt.client_id,
        ));
        AppState {
            config: Arc::new(config),
            pool,
            clock,
            verifier,
            static_root: PathBuf::from("frontend/build"),
        }
    }
}

/// The whole HTTP application.
pub fn app(state: AppState) -> Router {
    app_with_routes(state, Router::new())
}

/// The application plus `extra` routes, registered before the SPA fallback and under the same
/// CORS layer. Used by tests (for example U-00c's test-only guarded route); production uses `app`.
pub fn app_with_routes(state: AppState, extra: Router<AppState>) -> Router {
    let index = state.static_root.join("index.html");
    // SPA (A-19): `GET /` is the index; any other unknown path serves a static file or the index,
    // with 200 (Ktor `singlePageApplication { react(...) }`).
    let spa = ServeDir::new(&state.static_root).fallback(ServeFile::new(&index));

    Router::new()
        .route("/health-check", get(http::health::health_check))
        .route_service("/", ServeFile::new(&index))
        .merge(extra)
        .fallback_service(spa)
        .layer(middleware::from_fn(http::decode::reject_bad_query))
        .layer(middleware::from_fn(http::cors::cors))
        .with_state(state)
}

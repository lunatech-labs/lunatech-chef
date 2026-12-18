//! Lunatech Chef service (Rust target, ADR-002). `app(state)` builds the router; `main.rs` wires
//! it to the environment. The lead owns this file; a unit registers its routes in
//! `http::routes()`, not here.

pub mod config;
pub mod domain;
pub mod http;
pub mod integrations;
pub mod jobs;
pub mod store;

use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::http::Method;
use axum::http::StatusCode;
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::{MethodRouter, any_service, get};
use sqlx::PgPool;
use tower_http::services::{ServeDir, ServeFile};

use crate::config::Config;
use crate::domain::auth::TokenVerifier;
use crate::domain::clock::Clock;
use crate::domain::report::WorkbookWriter;
use crate::integrations::keycloak::KeycloakVerifier;
use crate::integrations::workbook::XlsxWriter;

/// Everything a request handler may need. Cheap to clone. Later units add their trait objects
/// (`Arc<dyn TokenVerifier>` in U-00c, `WorkbookWriter` in U-07) as named fields, set in `new` from
/// `config`, and replaceable in tests by assigning the field. A trait object only a job uses
/// (`Mailer`, `SlackApi`) is held by the job, not here.
#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub pool: PgPool,
    pub clock: Arc<dyn Clock>,
    /// Keycloak token verification (U-00c). Tests replace it with a verifier on a fake JWKS.
    pub verifier: Arc<dyn TokenVerifier>,
    /// The report workbook bytes (U-07): `XlsxWriter`; the monthly job (U-08) writes the same book.
    pub workbook: Arc<dyn WorkbookWriter>,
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
            workbook: Arc::new(XlsxWriter),
            static_root: PathBuf::from("frontend/build"),
        }
    }
}

/// An SPA route: GET reaches `service` (a bad query on it is a 400); another method is an empty
/// 404 (golden DECODE 171-173, 175, 184-187; CORS 122). HEAD arrives here renamed by
/// `http::edge::before_routing`, so it is a 404 too.
fn spa_route(route: MethodRouter<AppState>) -> MethodRouter<AppState> {
    route.layer(middleware::from_fn(spa_guard))
}

async fn spa_guard(req: axum::extract::Request, next: middleware::Next) -> Response {
    if req.method() == Method::GET {
        http::decode::reject_bad_query(req, next).await
    } else {
        StatusCode::NOT_FOUND.into_response()
    }
}

/// The whole HTTP application.
pub fn app(state: AppState) -> Router {
    app_with_routes(state, http::routes())
}

/// The application plus `extra` routes, registered before the SPA fallback and under the same
/// CORS layer. Used by tests (for example U-00c's test-only guarded route); production uses `app`.
pub fn app_with_routes(state: AppState, extra: Router<AppState>) -> Router {
    let index = state.static_root.join("index.html");
    // SPA (A-19): `GET /` is the index; any other unknown path serves a static file or the index,
    // with 200 (Ktor `singlePageApplication { react(...) }`).
    let spa = ServeDir::new(&state.static_root).fallback(ServeFile::new(&index));

    // The bad-query 400 runs only on calls that match a route (`http::decode::reject_bad_query`).
    // Rule for every unit: API routes are added before `route_layer`, or they skip the 400; the
    // 405 of a known path with another method is set after it, so it escapes the check
    // (DECODE 174, 192). The SPA routes check their own query (`spa_route`).
    // API routes are flat and method-specific: no `nest` (`LegacyParams` reads the full path) and
    // no `any(..)` (HEAD arrives renamed and must match no route).
    let routes = Router::new()
        .route("/health-check", get(http::health::health_check))
        .merge(extra)
        .route_layer(middleware::from_fn(http::decode::reject_bad_query))
        .method_not_allowed_fallback(|| async { StatusCode::METHOD_NOT_ALLOWED })
        .route("/", spa_route(any_service(ServeFile::new(&index))))
        .route("/{*path}", spa_route(any_service(spa)))
        .with_state(state);

    // Around routing, outermost last: the routing edge (path decoding, HEAD), CORS (Ktor's plugin
    // runs before routing), then `Allow` removed from every response (`http::edge`).
    Router::new()
        .fallback_service(routes)
        .layer(middleware::from_fn(http::edge::before_routing))
        .layer(middleware::from_fn(http::cors::cors))
        .layer(middleware::from_fn(http::edge::strip_allow))
}

//! Test helpers: an in-process server on port 0, a lazy pool that never connects, a temp SPA root.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use axum::Router;
use axum::extract::State;
use axum::routing::{get, put};
use chef::config::Config;
use chef::domain::clock::Clock;
use chef::domain::clock::FixedClock;
use chef::http::auth::{AdminOnly, AdminOnlyWrites, Principal};
use chef::integrations::keycloak::KeycloakVerifier;
use chef::{AppState, app, app_with_routes};
use chrono::NaiveDate;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

pub fn capture_day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 14).unwrap()
}

/// Settings with only the required variables set, everything else at the legacy default.
pub fn test_config() -> Config {
    Config::from_lookup(|name| match name {
        "POSTGRESQL_ADDON_HOST" => Some("127.0.0.1".into()),
        "POSTGRESQL_ADDON_PORT" => Some("1".into()),
        "POSTGRESQL_ADDON_DB" | "POSTGRESQL_ADDON_USER" | "POSTGRESQL_ADDON_PASSWORD" => {
            Some("test".into())
        }
        "MAILPACE_API_KEY" => Some("test".into()),
        _ => None,
    })
    .unwrap()
}

/// A state whose pool never connects (no route of U-00a touches the database).
pub fn state(static_root: &Path) -> AppState {
    let pool =
        PgPoolOptions::new().connect_lazy_with(PgConnectOptions::new().host("127.0.0.1").port(1));
    let mut s = AppState::new(test_config(), pool, Arc::new(FixedClock::on(capture_day())));
    s.static_root = static_root.to_path_buf();
    s
}

/// Serves `app(state)` on 127.0.0.1:0 and returns its base URL.
pub async fn spawn(state: AppState) -> String {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app(state)).await.unwrap();
    });
    format!("http://{addr}")
}

/// A fresh directory with an `index.html` and one asset, unique per test.
pub fn spa_root(tag: &str) -> PathBuf {
    spa_root_with(tag, "<html>index</html>")
}

/// [`spa_root`] with the text of `index.html` given.
pub fn spa_root_with(tag: &str, index: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("chef-spa-{}-{}", tag, std::process::id()));
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(dir.join("index.html"), index).unwrap();
    std::fs::write(dir.join("assets/app.js"), "console.log(1)").unwrap();
    dir
}

/// A file of the golden datasets, as JSON.
pub fn golden(rel: &str) -> serde_json::Value {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../.modernisation/golden")
        .join(rel);
    serde_json::from_str(
        &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())),
    )
    .unwrap()
}

/// The legacy schema, as Flyway builds it (`parity::schema`): V1..V12 in numeric order. Tests only
/// (DDL). A failure is a panic here, an error in the fixture.
pub async fn apply_legacy_schema(pool: &sqlx::PgPool) {
    parity::schema::apply_legacy_schema(pool, &parity::schema::legacy_migrations_dir())
        .await
        .unwrap_or_else(|e| panic!("{e}"));
}

async fn who(State(_): State<AppState>, p: Principal) -> String {
    format!(
        "{}|{}|{}",
        p.email,
        p.is_admin,
        p.user
            .map(|u| format!("{}:{}:{:?}", u.name, u.is_deleted, u.office_uuid))
            .unwrap_or_else(|| "none".into())
    )
}

async fn writes(_: AdminOnlyWrites) -> &'static str {
    "write-ok"
}

async fn admin(_: AdminOnly) -> &'static str {
    "admin-ok"
}

/// Test-only routes at the golden paths, so golden shapes replay as they were captured (U-00c's
/// guards, until the real routes of U-01 onwards replace them).
pub fn guarded_routes() -> Router<AppState> {
    Router::new()
        .route("/t/any", get(who))
        .route("/t/admin", get(admin))
        .route(
            "/offices",
            get(writes).post(writes).put(writes).delete(writes),
        )
        .route("/me", get(who))
        .route("/schedulesWithMenusInfo", get(who))
        .route("/users", get(who))
        .route("/reports", get(admin))
        .route("/attendances/{uuid}", put(who))
}

/// Like [`spawn`], with extra routes (`app_with_routes`); returns `host:port`.
pub async fn spawn_with_routes(state: AppState, extra: Router<AppState>) -> String {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let app = app_with_routes(state, extra);
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    addr.to_string()
}

/// The service's clock following the harness's shared clock (the one the fake Keycloak mints
/// tokens from), so that one clock moves for the capture's two days.
pub struct Following(pub parity::doubles::clock::SharedClock);

impl Clock for Following {
    fn now(&self) -> chrono::DateTime<chrono::Utc> {
        self.0.instant().unwrap_or_default()
    }
}

/// The real application (`chef::app`) over a fresh legacy schema in `pool`, with the fake Keycloak
/// as its token issuer and the service on the harness's shared clock. Returns `host:port`.
pub async fn real_app(
    pool: sqlx::PgPool,
    clock: &parity::doubles::clock::SharedClock,
    tag: &str,
) -> (String, parity::doubles::keycloak::FakeKeycloak) {
    use parity::doubles::keycloak::{CLIENT_ID, FakeKeycloak, ISSUER};
    apply_legacy_schema(&pool).await;
    let fake = FakeKeycloak::start(clock.clone()).await.unwrap();
    let mut s = state(&spa_root(tag));
    s.pool = pool;
    s.clock = Arc::new(Following(clock.clone()));
    s.verifier = Arc::new(KeycloakVerifier::new(&fake.jwks_url, ISSUER, CLIENT_ID));
    let base = spawn(s).await;
    (base.strip_prefix("http://").unwrap().to_owned(), fake)
}

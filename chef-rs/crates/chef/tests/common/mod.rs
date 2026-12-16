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
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("chef-spa-{}-{}-{n}", tag, std::process::id()));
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

/// Test-only routes at the golden paths, for the tests that put their own routes in through
/// `app_with_routes` (U-00c's guards). The real routes are in `chef::http::routes()`; `/offices`
/// here is obsolete since U-01 and kept only for `auth.rs`.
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
        self.0
            .instant()
            .expect("the shared clock holds a valid instant")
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

// ---- seeding and raw calls, for the units that need lunches, offices and a real app

use uuid::Uuid;

pub async fn seed_office(pool: &sqlx::PgPool, uuid: Uuid, city: &str) {
    sqlx::query(
        "INSERT INTO offices (uuid, city, country, is_deleted) VALUES ($1, $2, 'NL', false)",
    )
    .bind(uuid)
    .bind(city)
    .execute(pool)
    .await
    .unwrap();
}

pub async fn seed_menu(pool: &sqlx::PgPool, uuid: Uuid) {
    sqlx::query("INSERT INTO menus (uuid, name, is_deleted) VALUES ($1, 'm', false)")
        .bind(uuid)
        .execute(pool)
        .await
        .unwrap();
}

pub async fn seed_person(pool: &sqlx::PgPool, uuid: Uuid) {
    sqlx::query(
        "INSERT INTO users (uuid, name, email_address, is_deleted) VALUES ($1, 'p', $2, false)",
    )
    .bind(uuid)
    .bind(format!("{uuid}@x.y"))
    .execute(pool)
    .await
    .unwrap();
}

/// A lunch with one attendance (uuid + 1) and one guest count (uuid + 2).
pub async fn seed_lunch(
    pool: &sqlx::PgPool,
    uuid: Uuid,
    office: Uuid,
    menu: Uuid,
    date: NaiveDate,
    deleted: bool,
    user: Uuid,
) {
    sqlx::query(
        "INSERT INTO schedules (uuid, menu_uuid, date, office_uuid, is_deleted) VALUES ($1, $2, $3, $4, $5)",
    )
    .bind(uuid)
    .bind(menu)
    .bind(date)
    .bind(office)
    .bind(deleted)
    .execute(pool)
    .await
    .unwrap();
    let next = |n: u128| Uuid::from_u128(uuid.as_u128() + n);
    sqlx::query("INSERT INTO attendances (uuid, schedule_uuid, user_uuid, is_attending, is_deleted) VALUES ($1, $2, $3, true, false)")
        .bind(next(1)).bind(uuid).bind(user).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO external_attendances (uuid, schedule_uuid, attendances_count, is_deleted) VALUES ($1, $2, 2, false)")
        .bind(next(2)).bind(uuid).execute(pool).await.unwrap();
}

/// `(lunch, its attendance, its guest count)` deleted flags.
pub async fn lunch_flags(pool: &sqlx::PgPool, lunch: Uuid) -> (bool, bool, bool) {
    let l: bool = sqlx::query_scalar("SELECT is_deleted FROM schedules WHERE uuid = $1")
        .bind(lunch)
        .fetch_one(pool)
        .await
        .unwrap();
    let a: bool = sqlx::query_scalar("SELECT is_deleted FROM attendances WHERE schedule_uuid = $1")
        .bind(lunch)
        .fetch_one(pool)
        .await
        .unwrap();
    let e: bool =
        sqlx::query_scalar("SELECT is_deleted FROM external_attendances WHERE schedule_uuid = $1")
            .bind(lunch)
            .fetch_one(pool)
            .await
            .unwrap();
    (l, a, e)
}

pub struct HttpAnswer {
    pub status: u16,
    pub content_type: Option<String>,
    pub body: String,
}

/// One raw request to `addr` (`host:port`) with an optional bearer token, content type and body.
pub async fn http_call(
    addr: &str,
    method: &str,
    path: &str,
    token: Option<&str>,
    ct: Option<&str>,
    body: &[u8],
) -> HttpAnswer {
    use parity::client::{ClientConfig, HttpRequest, send};
    let mut headers = vec![
        ("Host".to_owned(), addr.to_owned()),
        ("Connection".to_owned(), "close".to_owned()),
    ];
    if let Some(t) = token {
        headers.push(("Authorization".into(), format!("Bearer {t}")));
    }
    if let Some(c) = ct {
        headers.push(("Content-Type".into(), c.into()));
    }
    let send_body = !(body.is_empty() && method != "POST" && method != "PUT");
    if send_body {
        headers.push(("Content-Length".into(), body.len().to_string()));
    }
    let req = HttpRequest {
        method: method.into(),
        target: path.into(),
        headers,
        body: send_body.then(|| body.to_vec()),
    };
    let r = send(addr, &req, &ClientConfig::default()).await.unwrap();
    HttpAnswer {
        status: r.status,
        content_type: r.first("content-type").map(str::to_owned),
        body: String::from_utf8_lossy(&r.body).into_owned(),
    }
}

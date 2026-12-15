//! Test helpers: an in-process server on port 0, a lazy pool that never connects, a temp SPA root.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use chef::config::Config;
use chef::domain::clock::FixedClock;
use chef::{AppState, app};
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
    let dir = std::env::temp_dir().join(format!("chef-spa-{}-{}", tag, std::process::id()));
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(dir.join("index.html"), "<html>index</html>").unwrap();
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

/// The legacy schema, as Flyway builds it: `src/main/resources/db/migration/V*.sql` applied in
/// **numeric** version order (V1, V2, ..., V12; never lexically). Tests only (DDL).
pub async fn apply_legacy_schema(pool: &sqlx::PgPool) {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../src/main/resources/db/migration");
    let mut files: Vec<(u64, PathBuf)> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter_map(|p| {
            let name = p.file_name()?.to_str()?.to_string();
            let v = name
                .strip_prefix('V')?
                .split("__")
                .next()?
                .parse::<u64>()
                .ok()?;
            Some((v, p))
        })
        .collect();
    files.sort();
    assert_eq!(files.len(), 12, "V1..V12");
    for (_, f) in files {
        sqlx::raw_sql(sqlx::AssertSqlSafe(std::fs::read_to_string(&f).unwrap()))
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("{}: {e}", f.display()));
    }
}

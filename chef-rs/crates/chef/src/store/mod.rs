//! Database access. One function per legacy service operation, with the legacy transaction
//! boundaries. The service never migrates (ADR-002): the schema is the legacy Flyway V1..V12.

pub mod attendances;
pub mod attendances_for_slackbot;
pub mod attendances_with_schedule_info;
pub mod cascade;
pub mod dishes;
pub mod external_attendances;
pub mod external_attendances_with_schedule_info;
pub mod menus;
pub mod menus_with_dishes;
pub mod offices;
pub mod recurrent_schedules;
pub mod recurrent_schedules_with_menu_info;
pub mod reports;
pub mod schedules;
pub mod schedules_with_attendance_info;
pub mod schedules_with_menu_info;
pub mod users;

use std::time::Duration;

use sqlx::postgres::{PgConnectOptions, PgPool, PgPoolOptions, PgSslMode};

use crate::config::DatabaseConfig;

/// The connection pool, under a name `jobs` may use (it never names `sqlx`, see `tests/architecture.rs`).
pub type Pool = PgPool;

/// A failed database operation, as `http` sees it: the message only (the legacy turns every
/// exception into a status and its message; `http` never names `sqlx`, see `tests/architecture.rs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreError(pub String);

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<sqlx::Error> for StoreError {
    fn from(e: sqlx::Error) -> Self {
        StoreError(e.to_string())
    }
}

/// Hikari settings of `persistence/Database.kt`: pool size from config, 5-minute max lifetime.
pub fn pool_options(max_pool_size: u32) -> PgPoolOptions {
    PgPoolOptions::new()
        .max_connections(max_pool_size)
        .max_lifetime(Duration::from_secs(5 * 60))
}

/// Connection settings from the legacy `POSTGRESQL_ADDON_*` variables. TLS mode is set explicitly
/// to `prefer`, the pgjdbc default the legacy used, so a stray `PGSSLMODE` cannot change it.
/// Note: sqlx still reads `PGOPTIONS`, `PGAPPNAME` and `.pgpass` when set; none is set in production.
pub fn connect_options(cfg: &DatabaseConfig) -> Result<PgConnectOptions, String> {
    let port: u16 = cfg
        .port
        .parse()
        .map_err(|_| format!("POSTGRESQL_ADDON_PORT is not a port: {:?}", cfg.port))?;
    Ok(PgConnectOptions::new()
        .host(&cfg.host)
        .port(port)
        .database(&cfg.db)
        .username(&cfg.user)
        .password(&cfg.password)
        .ssl_mode(PgSslMode::Prefer))
}

/// Opens the pool lazily: no connection until the first query.
pub fn connect_lazy(cfg: &DatabaseConfig) -> Result<PgPool, String> {
    Ok(pool_options(cfg.max_pool_size).connect_lazy_with(connect_options(cfg)?))
}

/// The highest successfully applied Flyway version, compared numerically (the `version` column is
/// a varchar, so a text `max()` would say "9" > "12"). Read-only. `None` when no version row exists.
pub async fn schema_version(pool: &PgPool) -> Result<Option<Vec<u64>>, sqlx::Error> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT version FROM flyway_schema_history WHERE success = true AND version IS NOT NULL",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.iter().filter_map(|(v,)| parse_version(v)).max())
}

/// Flyway versions are dot- or underscore-separated numbers (`12`, `1.1`, `2_3`).
pub fn parse_version(v: &str) -> Option<Vec<u64>> {
    v.split(['.', '_'])
        .map(|p| p.trim().parse::<u64>().ok())
        .collect()
}

/// The only schema version this service runs on (B-04 retired, ADR-002 amendment 1).
pub const EXPECTED_SCHEMA_VERSION: u64 = 12;

/// The startup decision of `main.rs`: `Ok` to start, `Err` with the reason to refuse.
pub async fn check_schema(pool: &PgPool) -> Result<(), String> {
    match schema_version(pool).await {
        Ok(v) if is_expected_version(&v) => Ok(()),
        Ok(v) => Err(format!(
            "schema version {v:?}, expected V{EXPECTED_SCHEMA_VERSION}"
        )),
        Err(e) => Err(format!("cannot read flyway_schema_history: {e}")),
    }
}

/// True when the latest successful Flyway version is exactly 12.
pub fn is_expected_version(v: &Option<Vec<u64>>) -> bool {
    v.as_deref() == Some(&[EXPECTED_SCHEMA_VERSION][..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        let mut vs: Vec<Vec<u64>> = ["1", "2", "9", "10", "11", "12"]
            .iter()
            .filter_map(|v| parse_version(v))
            .collect();
        vs.sort();
        assert_eq!(vs.last(), Some(&vec![12]));
        assert_eq!(parse_version("1.1"), Some(vec![1, 1]));
        assert_eq!(parse_version("x"), None);
    }

    #[test]
    fn only_twelve_is_expected() {
        assert!(is_expected_version(&Some(vec![12])));
        assert!(!is_expected_version(&Some(vec![11])));
        assert!(!is_expected_version(&Some(vec![13])));
        assert!(!is_expected_version(&Some(vec![12, 1])));
        assert!(!is_expected_version(&None));
    }
}

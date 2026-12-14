//! Wiring only (lead-owned): settings, logging, the database, the schema check, the server.

use std::process::ExitCode;
use std::sync::Arc;

use chef::config::Config;
use chef::domain::clock::AmsterdamClock;
use chef::{AppState, app, store};
use tracing::{error, info};
use tracing_subscriber::filter::LevelFilter;

/// `LOGLEVEL` holds a logback level name (`logback.xml:8`); unknown names fall back to INFO.
fn level(name: &str) -> LevelFilter {
    match name.trim().to_ascii_uppercase().as_str() {
        "OFF" => LevelFilter::OFF,
        "ERROR" => LevelFilter::ERROR,
        "WARN" => LevelFilter::WARN,
        "DEBUG" => LevelFilter::DEBUG,
        "TRACE" | "ALL" => LevelFilter::TRACE,
        _ => LevelFilter::INFO,
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let config = match Config::from_env() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Configuration error: {e}");
            return ExitCode::FAILURE;
        }
    };
    tracing_subscriber::fmt()
        .with_max_level(level(&config.log_level))
        .init();
    info!("Booting up!!");

    let pool = match store::connect_lazy(&config.database) {
        Ok(p) => p,
        Err(e) => {
            error!("Database configuration error: {e}");
            return ExitCode::FAILURE;
        }
    };

    // B-04 is retired (ADR-002 amendment 1): the legacy Flyway owns the schema. Refuse to run on
    // anything but V12. The check lives here, not in `app`, so tests on the raw schema still run.
    match store::schema_version(&pool).await {
        Ok(v) if store::is_expected_version(&v) => {
            info!("Schema at V{}", store::EXPECTED_SCHEMA_VERSION)
        }
        Ok(v) => {
            error!(
                "Refusing to start: schema version {v:?}, expected V{}",
                store::EXPECTED_SCHEMA_VERSION
            );
            return ExitCode::FAILURE;
        }
        Err(e) => {
            error!("Refusing to start: cannot read flyway_schema_history: {e}");
            return ExitCode::FAILURE;
        }
    }

    let state = AppState::new(pool, Arc::new(AmsterdamClock));
    let listener = match tokio::net::TcpListener::bind(("0.0.0.0", config.port)).await {
        Ok(l) => l,
        Err(e) => {
            error!("Cannot listen on port {}: {e}", config.port);
            return ExitCode::FAILURE;
        }
    };
    info!("The chef app is ready to roll");
    if let Err(e) = axum::serve(listener, app(state)).await {
        error!("Server stopped: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

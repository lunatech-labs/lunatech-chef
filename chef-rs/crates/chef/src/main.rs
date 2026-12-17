//! Wiring only (lead-owned): settings, logging, the database, the schema check, the server.

use std::process::ExitCode;
use std::sync::Arc;

use chef::config::Config;
use chef::domain::clock::{AmsterdamClock, Clock};
use chef::jobs::cron::{QuartzCron, run_forever};
use chef::jobs::recurrent_schedules;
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

/// Ctrl-C or SIGTERM (Clever Cloud stops instances with SIGTERM).
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = term => {},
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
    if let Err(reason) = store::check_schema(&pool).await {
        error!("Refusing to start: {reason}");
        return ExitCode::FAILURE;
    }
    info!("Schema at V{}", store::EXPECTED_SCHEMA_VERSION);

    // `Application.kt:146-156`: the recurrent job is scheduled only when enabled; an expression
    // Quartz would refuse stops the start
    let recurrent = if config.recurrent_schedules.enabled {
        match QuartzCron::parse(&config.recurrent_schedules.cron) {
            Ok(cron) => Some(cron),
            Err(e) => {
                error!("Refusing to start: RECURRENT_SCHEDULES_CRON: {e}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        None
    };

    let port = config.port;
    let clock: Arc<dyn Clock> = Arc::new(AmsterdamClock);
    if let Some(cron) = recurrent {
        let (pool, clock) = (pool.clone(), clock.clone());
        tokio::spawn(run_forever(cron, clock.clone(), move || {
            let (pool, clock) = (pool.clone(), clock.clone());
            async move {
                if let Err(e) = recurrent_schedules::run(&pool, clock.today()).await {
                    error!("The recurrent schedules job failed: {e}");
                }
            }
        }));
    }
    let state = AppState::new(config, pool, clock);
    let listener = match tokio::net::TcpListener::bind(("0.0.0.0", port)).await {
        Ok(l) => l,
        Err(e) => {
            error!("Cannot listen on port {port}: {e}");
            return ExitCode::FAILURE;
        }
    };
    info!("The chef app is ready to roll");
    let served = axum::serve(listener, app(state))
        .with_graceful_shutdown(shutdown_signal())
        .await;
    info!("Time to clean up");
    if let Err(e) = served {
        error!("Server stopped: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

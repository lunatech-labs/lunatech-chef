//! Wiring only (lead-owned): settings, logging, the database, the schema check, the server.

use std::process::ExitCode;
use std::sync::Arc;

use chef::config::Config;
use chef::domain::clock::{AmsterdamClock, Clock};
use chef::domain::mail::MailSettings;
use chef::domain::report::WorkbookWriter;
use chef::integrations::mail::SmtpMailer;
use chef::integrations::slack::SlackClient;
use chef::integrations::workbook::XlsxWriter;
use chef::jobs::{monthly_report, recurrent_schedules, slack_reminders};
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
    let port = config.port;
    let clock: Arc<dyn Clock> = Arc::new(AmsterdamClock);
    let recurrent = &config.recurrent_schedules;
    let job = match recurrent_schedules::start(
        recurrent.enabled,
        &recurrent.cron,
        pool.clone(),
        clock.clone(),
    ) {
        Ok(handle) => handle,
        Err(e) => {
            error!("Refusing to start: RECURRENT_SCHEDULES_CRON: {e}");
            return ExitCode::FAILURE;
        }
    };
    // `Application.kt:156-165`: the monthly report job, only when enabled; the mailer is built at
    // start from `MailerConfig` (`Application.kt:105`); nothing is connected before a run sends
    let monthly = &config.monthly_reports;
    let mailer = Arc::new(SmtpMailer::new(
        &config.mailer.host,
        config.mailer.port,
        &config.mailer.user,
        &config.mailer.password,
    ));
    let writer: Arc<dyn WorkbookWriter> = Arc::new(XlsxWriter);
    let report_job = match monthly_report::start(
        monthly.enabled,
        &monthly.cron,
        pool.clone(),
        clock.clone(),
        mailer,
        writer,
        MailSettings {
            from: config.monthly_report_email.from.clone(),
            to: config.monthly_report_email.to.clone(),
            subject: config.monthly_report_email.subject.clone(),
        },
    ) {
        Ok(handle) => handle,
        Err(e) => {
            error!("Refusing to start: MONTHLY_REPORTS_CRON: {e}");
            return ExitCode::FAILURE;
        }
    };
    // `Application.kt:141-143,166-168`: the Slack client is built at start (nothing is called before
    // a run), the reminder job only when `SLACKBOT_ENABLED`
    let slackbot = &config.slackbot;
    let slack = match SlackClient::new(&slackbot.token, &slackbot.api_base_url) {
        Ok(client) => Arc::new(client),
        Err(e) => {
            error!("Refusing to start: the Slack client: {e}");
            return ExitCode::FAILURE;
        }
    };
    let reminder_job = match slack_reminders::start(
        slackbot.enabled,
        &slackbot.cron,
        pool.clone(),
        clock.clone(),
        slack,
    ) {
        Ok(handle) => handle,
        Err(e) => {
            error!("Refusing to start: SLACKBOT_CRON: {e}");
            return ExitCode::FAILURE;
        }
    };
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
    // the legacy stops Quartz with the JVM; the loop ends here, a run in flight is cut with the runtime
    for job in [job, report_job, reminder_job].into_iter().flatten() {
        job.abort();
    }
    if let Err(e) = served {
        error!("Server stopped: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

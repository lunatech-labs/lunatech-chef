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
        // the capture's signing secret (`manifest.slack.secret`): the harness signs with it
        "SLACK_SIGNING_SECRET" => Some("golden-capture-signing-secret".into()),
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

/// The text of the golden's `index.html` (the legacy's built single-page app): the body of the SPA
/// steps 199, 200 and 202. The replays serve it as the SPA root, so that those steps compare.
pub fn golden_index() -> String {
    let sc = parity::scenario::Scenario::load(&parity::golden_dir()).unwrap();
    match &sc.step(200).unwrap().expected.body {
        serde_json::Value::String(s) => s.clone(),
        other => panic!("step 200: {other}"),
    }
}

/// The real application (`chef::app`) over a fresh legacy schema in `pool`, with the fake Keycloak
/// as its token issuer and the service on the harness's shared clock. Returns `host:port`.
pub async fn real_app(
    pool: sqlx::PgPool,
    clock: &parity::doubles::clock::SharedClock,
    tag: &str,
) -> (String, parity::doubles::keycloak::FakeKeycloak) {
    real_app_with(pool, clock, tag, |_| {}).await
}

/// [`real_app`] with the state changed by `tweak` before the service starts (a double of a port).
pub async fn real_app_with(
    pool: sqlx::PgPool,
    clock: &parity::doubles::clock::SharedClock,
    tag: &str,
    tweak: impl FnOnce(&mut AppState),
) -> (String, parity::doubles::keycloak::FakeKeycloak) {
    use parity::doubles::keycloak::{CLIENT_ID, FakeKeycloak, ISSUER};
    apply_legacy_schema(&pool).await;
    let fake = FakeKeycloak::start(clock.clone()).await.unwrap();
    let mut s = state(&spa_root(tag));
    s.pool = pool;
    s.clock = Arc::new(Following(clock.clone()));
    s.verifier = Arc::new(KeycloakVerifier::new(&fake.jwks_url, ISSUER, CLIENT_ID));
    tweak(&mut s);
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

#[derive(Debug)]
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

/// One raw request with the headers given as they are (a signed Slack callback has no token).
pub async fn http_call_with_headers(
    addr: &str,
    method: &str,
    path: &str,
    extra: &[(String, String)],
    body: &[u8],
) -> HttpAnswer {
    use parity::client::{ClientConfig, HttpRequest, send};
    let mut headers = vec![
        ("Host".to_owned(), addr.to_owned()),
        ("Connection".to_owned(), "close".to_owned()),
        ("Content-Length".to_owned(), body.len().to_string()),
    ];
    headers.extend(extra.iter().cloned());
    let req = HttpRequest {
        method: method.into(),
        target: path.into(),
        headers,
        body: Some(body.to_vec()),
    };
    let r = send(addr, &req, &ClientConfig::default()).await.unwrap();
    HttpAnswer {
        status: r.status,
        content_type: r.first("content-type").map(str::to_owned),
        body: String::from_utf8_lossy(&r.body).into_owned(),
    }
}

// ---- the replay of a unit's golden steps through the real app

use parity::labels::Labels;
use parity::outcome::Report;
use parity::replay::{BoxFuture, Hooks, Replay, Selection};

/// Moves the shared clock to noon in Amsterdam on the capture day of the step about to run (the
/// loop has already set the labels' day from the manifest's ranges), and records the day it set.
pub struct FollowsTheCaptureDay {
    pub clock: parity::doubles::clock::SharedClock,
    /// The `(step, day)` pairs the hook set.
    pub days: std::sync::Arc<std::sync::Mutex<Vec<(u32, NaiveDate)>>>,
    /// Labels to bind before the first step: the state a unit seeds by SQL (a rule whose label is
    /// already bound does not run).
    pub binds: Vec<(Uuid, String)>,
    /// The database the jobs of the capture run against (`trigger`): `None` ignores them.
    pub pool: Option<sqlx::PgPool>,
    /// Run every step on this day instead of its capture day: the DECODE steps (130+) were
    /// captured on 2026-12-15 "after replaying steps 001-129 on that day", so what they read of
    /// the earlier steps (the dates of the lunches a job made) is relative to that day.
    pub run_on: Option<NaiveDate>,
    /// The local SMTP sink and the real mailer pointed at it: the monthly job's mail (step 105).
    pub mail: Option<MonthlyMail>,
}

/// What the monthly-report trigger needs: the sink the golden mail is read from, the real
/// `SmtpMailer` that sends to it, and the settings of the capture (`golden/E-01`).
pub struct MonthlyMail {
    pub sink: parity::doubles::smtp::SmtpSink,
    pub mailer: chef::integrations::mail::SmtpMailer,
    pub settings: chef::domain::mail::MailSettings,
}

impl MonthlyMail {
    pub async fn start() -> MonthlyMail {
        let sink = parity::doubles::smtp::SmtpSink::start().await.unwrap();
        let (host, port) = sink.addr.split_once(':').unwrap();
        let mailer =
            chef::integrations::mail::SmtpMailer::new(host, port.parse().unwrap(), "key", "key");
        MonthlyMail {
            sink,
            mailer,
            settings: chef::domain::mail::MailSettings {
                from: "chef@lunatech.nl".into(),
                to: "golden-capture@example.invalid".into(),
                subject: "Lunatech chef monthly report".into(),
            },
        }
    }
}

impl Hooks for FollowsTheCaptureDay {
    fn before<'a>(
        &'a mut self,
        step: u32,
        labels: &'a mut Labels,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            for (uuid, label) in self.binds.drain(..) {
                labels.bind(&uuid.to_string(), &label);
            }
            if let Some(day) = self.run_on {
                labels.set_today(day);
            }
            self.clock
                .set_instant(chef::domain::clock::FixedClock::on(labels.today()).0);
            let seen = self.clock.instant().map(|t| t.date_naive());
            if let (Ok(mut days), Some(d)) = (self.days.lock(), seen) {
                days.push((step, d));
            }
            Ok(())
        })
    }

    /// A report answer is base64 text of a workbook: decoded and dumped cell by cell (U-07).
    fn workbook<'a>(&'a mut self, body: &'a [u8]) -> BoxFuture<'a, Option<serde_json::Value>> {
        Box::pin(async move { parity::doubles::workbook::decode_report_body(body).ok() })
    }

    /// The job the capture started at this point: run through its own function at the day of the
    /// step (nothing waits for a cron). The jobs of units not built yet are ignored.
    fn trigger<'a>(&'a mut self, name: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let Some(pool) = &self.pool else {
                return Ok(());
            };
            let today = self
                .clock
                .instant()
                .map(|t| t.with_timezone(&chrono_tz::Europe::Amsterdam).date_naive())
                .ok_or("the shared clock has no instant")?;
            match (name, &self.mail) {
                ("recurrent-schedules", _) => chef::jobs::recurrent_schedules::run(pool, today)
                    .await
                    .map(|_| ())
                    .map_err(|e| e.to_string()),
                ("monthly-report", Some(m)) => {
                    m.sink.clear();
                    chef::jobs::monthly_report::run(
                        pool,
                        today,
                        &m.mailer,
                        &chef::integrations::workbook::XlsxWriter,
                        &m.settings,
                    )
                    .await
                }
                _ => Ok(()),
            }
        })
    }

    /// The instant the service reads from its clock, in Unix seconds: the harness signs a Slack
    /// request with it (U-09), so the two must agree.
    fn now(&self) -> i64 {
        self.clock.instant().map_or(0, |t| t.timestamp())
    }

    /// The mail the monthly job sent (step 105): the sink's first message in the golden's shape.
    fn observe<'a>(&'a mut self, _step: u32) -> BoxFuture<'a, Option<serde_json::Value>> {
        Box::pin(async move {
            let m = self.mail.as_ref()?;
            m.sink
                .wait_for_message(std::time::Duration::from_secs(5))
                .await?;
            m.sink.observed()
        })
    }
}

/// Every unit built so far (the loop blocks a step that `requires` another). One unit per line.
#[rustfmt::skip]
pub const BUILT: &[&str] = &[
    "U-00a",
    "U-00c",
    "U-00d1",
    "U-00d2a",
    "U-00d2b",
    "U-01",
    "U-02",
    "U-03",
    "U-04",
    "U-05",
    "U-06",
    "U-07",
    "U-08",
    "U-09",
];

/// State a unit seeds by SQL before its replay, with the label the golden scenario knows it by
/// (`sql` takes the uuid as `$1`).
pub struct Seed {
    pub label: &'static str,
    pub uuid: Uuid,
    pub sql: &'static str,
}

/// Replays `selection` of the golden scenario through `chef::app` over a fresh schema, with the
/// fake Keycloak, and the service clock following the capture day of each step. Returns the report
/// and the `(step, day)` pairs the hook set.
pub async fn replay_through_app(
    pool: sqlx::PgPool,
    selection: Selection,
    tag: &str,
) -> (Report, Vec<(u32, NaiveDate)>) {
    replay_through_app_seeded(pool, selection, tag, &[]).await
}

/// [`replay_through_app`] after running each seed's SQL and binding its label (what the steps of
/// the units that are not replayed would have made: an office for a user's `officeUuid`).
pub async fn replay_through_app_seeded(
    pool: sqlx::PgPool,
    selection: Selection,
    tag: &str,
    seeds: &[Seed],
) -> (Report, Vec<(u32, NaiveDate)>) {
    replay_through_app_on(pool, selection, tag, seeds, None).await
}

/// [`replay_through_app_seeded`] with every step run on `day` when it is given (see
/// `FollowsTheCaptureDay`).
pub async fn replay_through_app_on(
    pool: sqlx::PgPool,
    selection: Selection,
    tag: &str,
    seeds: &[Seed],
    day: Option<NaiveDate>,
) -> (Report, Vec<(u32, NaiveDate)>) {
    let sc = parity::scenario::Scenario::load(&parity::golden_dir()).unwrap();
    let m = parity::manifest::Manifest::load(&parity::manifest_path()).unwrap();
    let clock = parity::doubles::clock::SharedClock::at(
        chef::domain::clock::FixedClock::on(capture_day()).0,
    );
    let index = golden_index();
    let (addr, fake) = real_app_with(pool.clone(), &clock, tag, |s| {
        s.static_root = spa_root_with(tag, &index);
    })
    .await;
    let mut binds = Vec::new();
    for seed in seeds {
        sqlx::query(sqlx::AssertSqlSafe(seed.sql))
            .bind(seed.uuid)
            .execute(&pool)
            .await
            .unwrap();
        binds.push((seed.uuid, seed.label.to_owned()));
    }
    let days = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut hooks = FollowsTheCaptureDay {
        clock,
        days: days.clone(),
        binds,
        pool: Some(pool.clone()),
        run_on: day,
        mail: Some(MonthlyMail::start().await),
    };
    let report = Replay::new(
        &sc,
        &m,
        addr,
        parity::client::ClientConfig::default(),
        BUILT.iter().copied(),
    )
    .run(&selection, &fake, &mut hooks)
    .await
    .unwrap();
    let days = days.lock().unwrap().clone();
    (report, days)
}

/// The real app with its fake Keycloak and shared clock (at the capture day), an admin and a
/// normal token; they live as long as this value.
pub struct Running {
    pub addr: String,
    pub admin: String,
    pub normal: String,
    pub pool: sqlx::PgPool,
    pub fake: parity::doubles::keycloak::FakeKeycloak,
    pub clock: parity::doubles::clock::SharedClock,
}

pub async fn running(pool: sqlx::PgPool, tag: &str) -> Running {
    running_with(pool, tag, |_| {}).await
}

/// [`running`] with the state changed by `tweak` first.
pub async fn running_with(
    pool: sqlx::PgPool,
    tag: &str,
    tweak: impl FnOnce(&mut AppState),
) -> Running {
    let clock = parity::doubles::clock::SharedClock::at(
        chef::domain::clock::FixedClock::on(capture_day()).0,
    );
    let (addr, fake) = real_app_with(pool.clone(), &clock, tag, tweak).await;
    let admin = fake.token("admin").unwrap().unwrap();
    let normal = fake.token("normal").unwrap().unwrap();
    Running {
        addr,
        admin,
        normal,
        pool,
        fake,
        clock,
    }
}

/// A uuid in a unit's own range: `prefix` is the unit's 16-bit tag (U-01 `0x1000`, U-02 `0x2000`,
/// U-03 `0x4000`), `n` the counter, so seeds of different tests never collide by accident.
pub fn uuid_in(prefix: u16, n: u128) -> Uuid {
    Uuid::from_u128((u128::from(prefix) << 112) | (0x4000_8000_0000_0000_0000 + n))
}

/// The JSON of an answer (a panic naming the body when it is not JSON).
pub fn json_of(a: &HttpAnswer) -> serde_json::Value {
    serde_json::from_str(&a.body).unwrap_or_else(|e| panic!("{e}: {}", a.body))
}

/// The key order of the first object of a JSON array, as written (a parsed `Value` sorts them).
pub fn first_keys(body: &str) -> Vec<String> {
    let (mut keys, mut cur) = (Vec::new(), String::new());
    let (mut depth, mut in_str, mut esc, mut key_next) = (0, false, false, false);
    for c in body.chars() {
        if in_str {
            match (esc, c) {
                (true, _) => {
                    esc = false;
                    cur.push(c);
                }
                (false, '\\') => esc = true,
                (false, '"') => {
                    in_str = false;
                    if key_next && depth == 2 {
                        keys.push(cur.clone());
                    }
                    key_next = false;
                }
                _ => cur.push(c),
            }
            continue;
        }
        match c {
            '"' => {
                in_str = true;
                cur.clear();
            }
            '{' | '[' => {
                depth += 1;
                key_next = c == '{' && depth == 2;
            }
            '}' | ']' => {
                if depth == 2 && c == '}' {
                    return keys;
                }
                depth -= 1;
            }
            ',' if depth == 2 => key_next = true,
            _ => {}
        }
    }
    keys
}

# ADR-002: Target shape, data and stack

- **Status:** accepted
- **Decided by:** Tanguy Serrand (tech lead and app owner), in the Claude Code session
- **Date:** 2026-12-03

## Context
The legacy is one Kotlin 2.4 / Ktor 3.6 monolith (`build.gradle.kts:4,7`), about 3.9k lines. It has:
- 47 endpoints and 3 Quartz jobs (B-01..B-03);
- one PostgreSQL schema managed by Flyway V1..V12 (`src/main/resources/db/migration/`);
- a React 19 / Vite SPA of about 4.5k lines (`frontend/package.json`), served by the backend (A-01);
- integrations: Keycloak JWT (I-01), Slack (I-02, I-03), SMTP (I-04).

The screens must keep the same functionality and texts; their look may change (parity, 2026-12-01).

## Options
| Option | You gain | You pay |
|---|---|---|
| Same shape: one monolith, same schema, same database | The legacy code is the spec; golden datasets are enough; no data migration; the legacy can restart on the same database (rollback) | The old design limits stay until after go-live |
| Same shape, new schema | Cleaner model | Migration scripts, a signed mapping, reconciliation |
| New shape (services) | Independent deploys | Hidden behaviour moves; executable specs; about 15-30% more effort |
| Backend in Quarkus or Spring (Kotlin) | Jackson kept, so error texts come for free | Not the chosen direction |
| **Backend in Rust (axum + sqlx + tokio)** | Small, fast, memory-safe binary on the XS instance; compile-time checked SQL | JVM error texts rebuilt by hand; Quartz cron syntax, Flyway, Excel and Slack signature rebuilt with Rust libraries |
| Keep the SPA as is | One variable at a time | The SPA's look stays for now |

## Decision
- **Shape:** same shape, one monolith.
- **Data:** the same PostgreSQL schema and the same database. The Rust backend never migrates the schema: it is frozen at Flyway V12, and `flyway_schema_history` is left untouched. At startup the backend checks that the latest applied version is 12 and refuses to start otherwise.
- **Backend stack:** Rust with:
  - axum (HTTP), tokio (runtime);
  - sqlx with PostgreSQL (plain SQL, checked at compile time, no ORM);
  - tokio-cron-scheduler (jobs), jsonwebtoken (Keycloak JWKS), lettre (SMTP);
  - reqwest (Slack Web API), rust_xlsxwriter (report);
  - serde / serde_json (JSON), hmac and sha2 (Slack signatures);
  - also approved through the confirmed stack profile: chrono, uuid, tracing and tracing-subscriber; Rust edition 2024;
  - added after the step 2 review: chrono-tz (`Europe/Amsterdam`), base64 (A-47), tower-http only to serve `frontend/build` (its CORS layer adds a `vary` header, so CORS is written by hand), and sqlx-cli **only** for `cargo sqlx prepare`. The offline query data (`.sqlx/`) is committed and builds run with `SQLX_OFFLINE=true`, because there is no database at build time on Clever Cloud.
  - Exact versions are pinned in `rust/Cargo.lock` when the pilot is scaffolded. No other library without a tech lead review.
- **Frontend:** keep the React SPA in `frontend/` unchanged in this migration. The Rust backend serves its build as the legacy does (A-01). Frontend modernisation is out of scope and goes to the improvement backlog.
- **New code location:** `rust/` at the repository root: a Cargo workspace, outside the legacy tree.
- **Spec uplift:** not worth it. The shape is the same, so the legacy code and the golden datasets are the spec.

Added after the step 2 review (same day, Tanguy Serrand):
- **Table ownership and transactions:** a table-ownership map (`context/02-build.md`) says which module owns each table. Service functions take a sqlx executor or transaction, so a caller can hold one transaction across modules, exactly where the legacy does. Examples: office, menu, schedule and user deletes; first-login provisioning. Joined read queries live in the module that serves them, with the same SQL shape as the legacy (DISTINCT, ORDER BY, joins).
- **Configuration:** env vars only, with the defaults of `application.conf` coded in. No HOCON library. Before the double run, Q-6 must confirm whether production has an `override.conf` and what it holds.
- **Clock:** "today" comes from an injectable clock. A fixed date (`CHEF_FIXED_TODAY=YYYY-MM-DD`) is honoured only in a test build feature. The release binary always uses the real clock.
- **Logs:** keep the business log lines the capture reads ("Lunchbot should send a total of N messages", "will not send any message"). Emails are logged at debug only.

## Consequences
- The Rust backend is a drop-in replacement on the same port, environment variables, database and SPA build. The legacy can be restarted against the same database at any time.
- It reads the legacy configuration names (`application.conf` keys and env vars such as `SLACKBOT_CRON`, `RECURRENT_SCHEDULES_CRON`, `MONTHLY_REPORTS_CRON`). Cron values keep **Quartz syntax** (`0 0 10 ? * MON,TUE`, `application.conf:55-71`), so the backend must accept and interpret them exactly as Quartz does.
- The wire format stays exactly the same:
  - dates as `[y,m,d]` arrays;
  - `officeUuid` is `""` when empty in `GET /me` only (`Me.kt:34`), and JSON `null` everywhere else;
  - JSON field names and order of lists;
  - `Content-Type` values `application/json`, `text/plain; charset=UTF-8` and the xlsx MIME type, as in the golden files.
- Week numbers in the report follow the legacy `en_NL` locale (D-09): weeks start on Monday, and week 1 is the first week with at least 4 days. These are ISO weeks, computed explicitly, never from the OS locale.
- The guard allows writes under `rust/` only (`guard.json`).

## Instruction for task briefs
Write Rust (axum, sqlx, tokio) in `rust/` only, against the frozen V12 schema of the same database. Never run migrations, never touch `src/` or `frontend/`, and keep every wire format, config name and Quartz cron string of the legacy.

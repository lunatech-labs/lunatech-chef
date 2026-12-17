# ADR-002: Target shape, data and stack

- **Status:** accepted
- **Decided by:** Matheo Brise, client decider (stated in chat). The shape, the data model, Rust, the approved crate set, the frontend kept unchanged and the location `chef-rs/` were each chosen in chat.
- **Date:** 2026-12-14

## Context
- **Why modernise:** to change the target stack and to pilot the method (Q-1-12). It is not driven by cost or obsolescence (`risks.md`).
- **Legacy:** a Kotlin/Ktor monolith (4,560 lines), Ktorm, PostgreSQL with Flyway V1-V12, Quartz, Apache POI, simple-java-mail, Jackson, and a React 19 + Vite frontend (`inventory.md` census).
- **What the frontend touches:** only the HTTP API (A-01..A-19), which the golden data covers.
- **Hardest parity surfaces:**
  - workbook cells and sheet names (F-01, `ExcelService.kt`);
  - Quartz cron semantics (`application.conf:48-72`);
  - Jackson date arrays `[y,m,d]` (`Application.kt:196-201`);
  - the email fields (E-01, `MRJob.kt:49-60`);
  - Slack HMAC (`SlackInteraction.kt:70-92`).
- **Production:** a single instance, JVM in Europe/Amsterdam with en_NL (Q-1-05).

## Options
| Option | You gain | You pay |
|---|---|---|
| Same shape, same data model, shared DB | The legacy is the spec. Golden data is enough. No data migration. Rollback by restarting the legacy | Old design limits stay until after parity |
| Same shape, new DB | Cleaner model | Migration mapping, sync, reconciliation |
| New shape (services) | Freedom | 15-30% more work, executable specs needed, hidden ordering and transactions move |
| **Stack: Rust** (chosen) | Biggest change of stack, which is the stated aim | Every JVM library is replaced. The workbook, cron, date arrays, email and JWT must be rebuilt to match. The parity tests carry all the proof |
| Stack: Scala 3 on the JVM (recommended by Claude, not chosen) | The same POI, Quartz and Jackson libraries, so parity by construction | Less change of stack |
| Stack: Java + Quarkus, or Kotlin + Spring Boot | Small change | Not much of a stack change |

## Decision
- **Shape:** the same. One backend monolith serving the same HTTP API and the same three jobs.
- **Data:** the same model, **shared database**. The Rust service uses the existing 9 tables and columns unchanged. **It never runs or adds migrations.** The legacy Flyway history (V1-V12) stays the owner of the schema until after go-live. Tests build their database by applying `src/main/resources/db/migration/V1..V12` (read-only) in order.
- **Backend stack:** Rust. Approved crates:
  - `tokio`: runtime;
  - `axum`: HTTP;
  - `sqlx` with postgres: SQL, no ORM;
  - `serde` and `serde_json`: JSON, with a custom serializer for `[y, m, d]` dates;
  - `jsonwebtoken` and `reqwest`: Keycloak JWKS;
  - `rust_xlsxwriter`: workbook;
  - `lettre`: SMTP;
  - `tokio-cron-scheduler`: cron;
  - `hmac` and `sha2`: Slack signatures;
  - `chrono` and `chrono-tz`: dates;
  - `tracing`: logs.

  Exact versions are pinned in U-00 from the current stable releases and then frozen in `Cargo.lock`. Any other crate needs the lead's approval and an amendment to this ADR.
- **Frontend:** kept unchanged. `frontend/` is copied as is into `chef-rs/frontend/`. Its build output is served by the Rust service, like `Application.kt:225-257`. It is rewritten only after go-live, if ever.
- **New code location:** `chef-rs/` at the repository root, a Cargo workspace. Never inside the legacy tree.
- **Spec uplift:** not taken. The shape is the same, so the legacy code and the golden datasets are the spec, plus targeted unit tests: cron fire times, JWT edge cases, a December/January report (decider, 2026-12-14).

## Consequences
- **Parity:**
  - Every HTTP response must match the golden data under `parity.md`: status, JSON field names and values, the `[y,m,d]` dates, the error texts where not masked, the base64 body of `/reports`.
  - The workbook must match cell by cell, with the same sheet names. Weeks are ISO weeks, which is what en_NL gives the legacy.
  - The cron expressions keep their Quartz meaning: seconds field, `?`, day-of-week names, and the time zones of `SBSchedulerTrigger.kt:27` and of the JVM (Europe/Amsterdam).
- **Configuration:** the same names as `application.conf` where an environment variable exists (`POSTGRESQL_ADDON_*`, `JWK_*`, `MAILPACE_*`, `SLACK_*`, `*_ENABLED`, `*_CRON`, `EMAIL_RECIPIENTS`, `PORT`), so the Clever Cloud environment carries over. Add the Slack API base URL as a setting (IMP-1-11), defaulting to `https://slack.com/api`.
- **No schema change** before go-live, from either side.

## Instruction for task briefs
Write Rust in `chef-rs/` with only the crates approved in ADR-002. Use the existing tables as they are and never migrate. Match the legacy's JSON, date arrays, error texts, cron semantics and workbook cells exactly as in `golden/`.

## Amendment 1 (2026-12-14, after the target-architect and target-stack reviews)

- **Decided by:** Matheo Brise, client decider (stated in chat).
- **More approved crates for the service:**
  - `uuid` (v4 generation, serde);
  - `base64` (the `/reports` body, D-1-05);
  - `tower-http` (CORS as in `Application.kt:170-180`; static files and the SPA fallback as in `:225-257`);
  - `tracing-subscriber` (stdout, level from `LOGLEVEL`);
  - `serde_urlencoded` (the `/slack` form body, decoded after the HMAC check on the raw body).
- **Approved crates for the parity harness only (dev):**
  - `regex` (the UUID and date normaliser, as in `capture.py`);
  - `zip` and `quick-xml` (reading the workbook cells, as in `capture.py` `dump_xlsx`).
- **TLS:** one backend for every crate: **rustls**. Feature flags are chosen in U-00.
- **User cache: not reproduced.** The legacy keeps users by email in memory for ever (`UsersService.kt:34-35`), so fixes made by hand in the database stay invisible until a restart. The Rust service reads the database on every lookup. This is an **accepted, signed difference**: it shows only after manual database edits, which no golden case covers. It is not a defect fix (IMP-1-03 stays in the backlog for the design question).
- **JVM parse-error texts:** a new mask, signed on branch `shared/mask-jvm-parse-texts` (`parity.md`).
- **Environment variables to carry over**, the exhaustive list from `application.conf` and `logback.xml`:
  - `KTOR_ENV`, `PORT`;
  - `POSTGRESQL_ADDON_HOST`, `POSTGRESQL_ADDON_PORT`, `POSTGRESQL_ADDON_DB`, `POSTGRESQL_ADDON_USER`, `POSTGRESQL_ADDON_PASSWORD`, `POSTGRES_MAX_POOL_SIZE`;
  - `JWK_PROVIDER`, `JWK_ISSUER`, `JWT_CLIENT_ID`;
  - `EMAIL_RECIPIENTS`, `MAILPACE_SMTP_SERVER`, `MAILPACE_API_KEY`, `SENDGRID_PORT`;
  - `SLACKBOT_ENABLED`, `SLACK_USER_TOKEN`, `SLACK_SIGNING_SECRET`, `SLACKBOT_CRON`;
  - `RECURRENT_SCHEDULES_ENABLED`, `RECURRENT_SCHEDULES_CRON`, `MONTHLY_REPORTS_ENABLED`, `MONTHLY_REPORTS_CRON`;
  - `LOGLEVEL`.

  Defaults are as in `application.conf`. The Slack `publicUrl` stays `https://lunch.lunatech.nl` (`application.conf:57`, with no environment override). One new setting: the Slack API base URL (IMP-1-11), default `https://slack.com/api`.
- **Test seam: an injected clock.** "Today" comes from a clock held in the application state, defaulting to the Europe/Amsterdam wall clock. The parity harness pins it to the capture day (`golden/capture/last-capture.json`, 2026-12-14). Jobs take "today" as an argument, as `LunchReminderService.kt:29` already does. SQL never uses `CURRENT_DATE` or `now()`. The Slack timestamp check stays on the wall clock. Production behaviour does not change.
- **B-04 retired** (decider, 2026-12-14). The Rust service does not run Flyway. At startup it reads `flyway_schema_history`, read-only, and refuses to start unless the latest successful version is 12. U-00 builds the check. This is an accepted difference (`parity.md`).
- **Deployment** (Clever Cloud runtime, `.clever.json`, `clevercloud/`, the frontend build at deploy time) is a **"packaging and deploy" part of step 4**, owned by Matheo Brise (decider, 2026-12-14). It also settles whether the same Clever Cloud app can change runtime or a new app takes the domain, which matters for the rollback timing in ADR-004.

## Amendment 2 (2026-12-14, after the target-stack review of the U-00a brief)

- **Decided by:** Matheo Brise, client decider (stated in chat).
- **Cron:** `tokio-cron-scheduler` is **withdrawn** from the approved crates. It stores a fixed UTC offset taken when a job is created, so jobs would fire 1 h off after a DST change until a restart, unlike Quartz. It is replaced by **`croner`**, with Quartz-style weekday numbering (1 = SUN) enabled, plus a small tokio loop. The loop computes each next fire time in Europe/Amsterdam with `chrono-tz`.
- **CORS: reproduced, not approximated.** The legacy (Ktor CORS) answers 403 to a preflight or a request with an `Origin` that asks for a method or header it does not allow, and sends `Access-Control-Max-Age: 86400`. `tower-http`'s `CorsLayer` never rejects. CORS is therefore a small custom middleware with no new crate, checked against a new golden capture of the legacy's CORS answers (`golden/CORS`). `tower-http` stays approved for static files and the SPA fallback.
- **JWT `exp` is required: an accepted difference.** The legacy (java-jwt) accepts a token without `exp`. The Rust service rejects it. Keycloak always sets `exp`, so no real client is affected (`parity.md`, "Accepted differences"). `iss` and `aud` are **required**, as in the legacy (`KeycloakJwtAuthTest.kt:81`): jsonwebtoken does not require them by default.
- **One crypto provider: aws-lc-rs.** sqlx `tls-rustls-aws-lc-rs`; lettre without default features, on rustls with aws-lc-rs; reqwest with its default rustls and aws-lc-rs; jsonwebtoken with `aws_lc_rs`. No native-tls, no openssl, no ring: U-00a checks this with `cargo tree -e features`.

## Amendment 3 (2026-12-17, prepared at gate 3: facts of the build, to be accepted when the gate is signed)

- **Status:** accepted. Proposed by the preparers; accepted by Matheo Brise, client decider, when gate 3 was signed (stated in chat, 2026-12-17).
- **Decided by:** Matheo Brise, client decider (stated in chat).
- **`serde_urlencoded` is not used.** The incoming form of `POST /slack` and the outgoing forms of the Slack client are parsed and written by hand (`http/slack.rs`, `integrations/slack.rs`): the oracle (`oracle-slack.jsh`, `oracle-slack-client.jsh`) pins Ktor's exact rules (a limit of 1000 parts whose last one is the remainder, names without case, `+` kept, percent-decoding errors, and on the way out `*` as `%2A`, `~` kept), which the crate does not give.
- **Crates actually used, with the pins:** `croner =4.0.3` (amendment 2), `rust_xlsxwriter =0.104.0` (no default features), `lettre =0.11.26` (no default features; **raised from 0.11.24 at step 4: five advisories, `hardening.md`**; `builder`, `smtp-transport`, `tokio1`, `tokio1-rustls`, `aws-lc-rs`, `webpki-roots`: not `rustls-tls`, which pulls `ring`), `hmac =0.13.0` and `sha2 =0.11.3` (the Slack signature, now also in the service). `reqwest` keeps `rustls` only: no `form` feature, no proxy from the environment is used by the Slack client.
- **`zip` is in the service's dependency tree**, through `rust_xlsxwriter` (with its `deflate-zopfli` feature: pure Rust, no C library, no `ring`, `openssl` or `native-tls`; `verify.sh` checks the tree). Amendment 1 lists `zip` for the harness only: the harness's own use is unchanged.

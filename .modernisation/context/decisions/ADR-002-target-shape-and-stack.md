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
- **Spec uplift:** PROPOSED, not decided yet: not taken. The shape is the same, so the legacy code and the golden datasets are the spec. The decider confirms this at the plan checkpoint.

## Consequences
- **Parity:**
  - Every HTTP response must match the golden data under `parity.md`: status, JSON field names and values, the `[y,m,d]` dates, the error texts where not masked, the base64 body of `/reports`.
  - The workbook must match cell by cell, with the same sheet names. Weeks are ISO weeks, which is what en_NL gives the legacy.
  - The cron expressions keep their Quartz meaning: seconds field, `?`, day-of-week names, and the time zones of `SBSchedulerTrigger.kt:27` and of the JVM (Europe/Amsterdam).
- **Configuration:** the same names as `application.conf` where an environment variable exists (`POSTGRESQL_ADDON_*`, `JWK_*`, `MAILPACE_*`, `SLACK_*`, `*_ENABLED`, `*_CRON`, `EMAIL_RECIPIENTS`, `PORT`), so the Clever Cloud environment carries over. Add the Slack API base URL as a setting (IMP-1-11), defaulting to `https://slack.com/api`.
- **No schema change** before go-live, from either side.

## Instruction for task briefs
Write Rust in `chef-rs/` with only the crates approved in ADR-002. Use the existing tables as they are and never migrate. Match the legacy's JSON, date arrays, error texts, cron semantics and workbook cells exactly as in `golden/`.

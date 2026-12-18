# Context pack, layer 2: how we build

Lunatech Chef, target written in step 2 (2026-12-14) and revised after the target-architect and target-stack reviews the same day.

- Decisions: [ADR-001](decisions/ADR-001-parity-and-bugs.md) (parity and bugs), [ADR-002](decisions/ADR-002-target-shape-and-stack.md) (shape and stack, with amendment 1), [ADR-003](decisions/ADR-003-switch.md) (big bang), [ADR-004](decisions/ADR-004-safety-net.md) (rollback).
- Plan: [`backlog.md`](../backlog.md).

## Target architecture

- **One Rust service**, the same shape as the legacy:
  - one HTTP API, three scheduled jobs, the React build served as static files;
  - a single instance.
- **The shared PostgreSQL database**, with the 9 legacy tables unchanged:
  - the service never migrates, and contains no DDL outside tests;
  - B-04 is retired (ADR-002 amendment 1). At startup, `main.rs` only **reads** `flyway_schema_history` and refuses to start unless the latest successful version is **exactly** V12, as ADR-002 amendment 1 says. The check lives in `main.rs`, not in `app(state)`, so tests built from the raw V*.sql fixture (no history table) are not affected.
- **Layers** in `crates/chef/src`, each with its allowed dependencies:
  - `domain`: pure code. Types, date windows, "today" arithmetic, name-from-email, the report grouping and ISO weeks, the workbook cell model, the Slack message content. No framework crate: no axum, sqlx, reqwest, lettre, tokio or rust_xlsxwriter. It defines the traits the other layers implement (`Clock`, `TokenVerifier`, `Mailer`, `SlackApi`).
  - `store` → `domain`. **One function per legacy service operation**, with the legacy transaction boundary. Cross-table writes are allowed where the legacy does them (office, menu and schedule deletes, user delete, `insertWithEnrolment`). No transaction where the legacy has none (D-1-13).
  - `integrations` → `domain`. Implements `TokenVerifier` (the Keycloak JWKS), `SlackApi` and `Mailer` (lettre), and writes the workbook bytes (rust_xlsxwriter, from the `domain` cell model).
  - `http` → `domain`, `store`, and `integrations` only through the `domain` traits held in the application state. A route orchestrates only what the legacy route orchestrates (for example `routes/Schedules.kt:49-73`).
  - `jobs` → `domain`, `store`, and `integrations` through the traits.
  - `config` is a leaf. Every layer may read it.
- **Enforced by a test.** U-00 writes `crates/chef/tests/architecture.rs` first. It scans `src/<layer>/**/*.rs` and fails on:
  - an import in the wrong direction;
  - `axum`, `sqlx`, `reqwest`, `lettre`, `tokio`, `rust_xlsxwriter` or `tower-http` in `domain`;
  - `sqlx::` in `http`;
  - `CREATE`, `ALTER` or `DROP` outside `tests/`.

## Repository layout

```
chef-rs/
  Cargo.toml            workspace (the lead's file), with [workspace.lints]
  Cargo.lock            committed, versions frozen in U-00
  rust-toolchain.toml   stable 1.100.1, pinned (`rust-version` in `Cargo.toml` as well)
  crates/
    chef/               library + binary: src/lib.rs exposes `app(state) -> Router` and the job functions; src/main.rs only wires them
      src/{lib.rs, main.rs, config.rs, http/, jobs/, domain/, store/, integrations/}
      tests/architecture.rs
    parity/             dev-only harness: golden replay, label binding, D±n dates, xlsx cell dump, schema fixture
  frontend/             copy of the legacy frontend/, without node_modules/ and build/
  verify.sh             the one verify command
.github/workflows/chef-rs.yml   CI for chef-rs (the lead's file)
```

**Files every unit touches, owned by the lead.** A unit changes them as little as it can, and says so in its report. `http/mod.rs`, `store/mod.rs` and `domain/mod.rs` are in this list: a unit adds **its own lines only**, one `pub mod` per line and one `.merge(...)` in `http::routes()`, each in alphabetical order, so that two units conflict only trivially:
- `chef-rs/Cargo.toml`, `crates/chef/Cargo.toml`;
- `crates/chef/src/lib.rs` (the router and state assembly), `config.rs`, `main.rs`;
- `.github/workflows/chef-rs.yml`;
- also touched by units, and named in their reports: `Cargo.lock`, `integrations/mod.rs`, `jobs/mod.rs`, `http/decode.rs` (visibility), `tests/common/mod.rs` (`BUILT`, the replay hooks, `real_app_with`), `crates/parity/src/doubles/` (a unit adds the double of the outside system it owns). The rule stands: as little as possible, said in the report, and a new dependency needs the lead's decision in chat (U-05, U-07, U-08, U-09).

## Jobs and integrations (U-05 to U-09)

- **Jobs** (`src/jobs/`): `cron.rs` holds the Quartz expression (`QuartzCron`, evaluated in Europe/Amsterdam on the wall clock as Quartz does), a once-a-second `Ticker` and `spawn_scheduled(enabled, cron, clock, job)`: scheduled **only when enabled**, an expression Quartz would refuse stops the start, each run on its own task, a failing run is logged and the loop goes on. One module per job (`recurrent_schedules`, `monthly_report`, `slack_reminders`): `run(pool, today, ...)` takes "today" as an argument and ports; `start(...)` is the thin wrapper that `main.rs` calls and aborts at shutdown. Jobs use `domain`, `store` and the traits only.
- **Integrations** (`src/integrations/`): `keycloak.rs` (`TokenVerifier`), `workbook.rs` (`WorkbookWriter`, `rust_xlsxwriter`), `mail.rs` (`Mailer`, `lettre`, opportunistic STARTTLS, `AUTH LOGIN`), `slack.rs` (`SlackApi`, `reqwest`, the base URL a setting). Each implements a trait of `domain`; the transport is built when a call is made, never at start (a bad host fails a run, not the start, as in the legacy).
- **A JVM oracle** is the way to settle what a Java library does on the edge of its input (`oracle-*.jsh` + `jvm-oracle-*.json` in `tests/fixtures/jvm/`, the command in each header): the recipients of the mailer, the signature and form parsing of the Slack callback, the workbook of POI, Quartz's fire times.

## Standards and naming

- **Crates:** only ADR-002 and its amendments 1 and 2, at the versions pinned in U-00a. TLS is rustls with the single aws-lc-rs crypto provider. Anything else needs the lead's approval and another ADR-002 amendment.
- **Formatting and lints:** `rustfmt` defaults. `clippy` with warnings as errors, plus `unwrap_used` and `expect_used` denied outside tests (set in `[workspace.lints]`). No `unsafe`.
- **SQL:** runtime `sqlx::query` and `query_as`. **No compile-time macros** (`query!`, `query_as!`), so that clippy and CI need neither a live schema nor `sqlx-cli`. The SQL text is static (no `format!` or `concat!` in a store module, enforced by `architecture.rs`). Every `ORDER BY` is copied from the legacy exactly.
- **Rows and errors in `store` (lead, 2026-12-16, U-01):** each store module maps rows through a **private** `#[derive(sqlx::FromRow)]` struct with named fields and a `From<Row> for Domain` (a tuple of look-alike columns is a trap; `FromRow` cannot go on `domain` types, which may not name `sqlx`). Every store function that `http` or `jobs` call answers `Result<_, StoreError>` (the message only), never a `sqlx` type; helpers that run inside a store function's transaction (`cascade.rs`) and `store/mod.rs` are the exceptions (`architecture.rs`).
- **Random ids (lead, 2026-12-16, U-01):** `Uuid::new_v4()` may be called in `http`, `store` and `jobs`, where the legacy generates them (routes, services, the recurring job); never in `domain` or `integrations` (`architecture.rs`).
- **Names:** JSON field names, routes, query parameters and environment variables are exactly the legacy ones (ADR-002 amendment 1 lists the variables).
- **Time:**
  - "today" comes from the injected `Clock`, which defaults to the Europe/Amsterdam wall clock. SQL never uses `CURRENT_DATE` or `now()`. Jobs take "today" as an argument.
  - Weeks are ISO weeks (en_NL).
- **CORS:** a custom middleware reproducing Ktor's CORS: 403 on a refused preflight or method, `Access-Control-Max-Age: 86400`, sorted allow lists. Checked against `golden/CORS`.
  - Cron expressions are evaluated in Europe/Amsterdam with `croner` (Quartz weekdays) and a tokio loop, never in UTC (ADR-002 amendment 2).
- **Ordering in memory:** group in first-seen order, using a `Vec` of pairs, never a `HashMap`, and never `BTreeMap` for weeks (D-1-08). Never sort names in Rust: take the database order.

## Request decoding and errors (parity, not taste)

- **Request bodies are read by our own JSON tokenizer** in `http::json` (lead, 2026-12-15), not by `serde_json::Value`, from the raw `Bytes`. It keeps a number's text unchanged, keeps keys in order (duplicates up to Jackson's early build), checks UTF-8 only inside the tokens it reads, and stops after the root value as Jackson does. A UTF-8 BOM is skipped only on Jackson's byte path, not on the ISO-8859-1 path (U-00d2a). `serde_json` stays for responses and other uses.
- **Request types are plain structs in `domain::requests`** (lead, 2026-12-15), so `store` can take them as the legacy services take `routes.Updated*`; `JavaLocalDate` lives in `domain::dates`. Decoding them is `http`'s job.
- **No axum `Json`, `Path<Uuid>` or typed `Query` extractors on parity routes.** They answer 415, 422 or their own 400 texts. Take the raw body (`Bytes`) and the raw parameters, and decode them through shared helpers that answer the way the legacy does:
  - 400 with the message;
  - `Invalid UUID` (the `toUUIDOrNull` routes);
  - 400 through the StatusPages path (the `UUID.fromString` and `LocalDate.parse` routes; body masked, `parity.md`).
- **Kotlin data-class defaults decide missing fields** (`KotlinValueInstantiator`, JVM oracle). Missing `optOutLunches` or a dish flag becomes `false` or `""` (D-1-12). A missing or `null` primitive (`Int`, `Boolean`) without a default becomes `0` or `false`, and a `null` primitive with a default becomes `0` or `false` too. A missing object field (`String`, `UUID`, `LocalDate`, `List`) takes its default, or `null` when nullable, else 400; a `null` into a non-null object field is 400 even with a default.
- **Status codes and texts:**
  - 401 `Token is not valid or has expired`;
  - 403 `Administrator rights required`;
  - 404 with an empty body;
  - 500 on an unexpected write count;
  - a route catch-all gives 400 with a message (D-1-11).
  - `POST /offices` errors still answer `application/json`: the mask covers the body only.
- **JWT exactly as java-jwt:**
  - leeway 0, `exp` required, issuer and audience exact (string or array);
  - `email_verified` must be JSON `true`, and the `email` claim must be present;
  - a `roles` claim that is not an array of strings means no roles, not an invalid token;
  - an unknown `kid` refetches the JWKS, cached as `Application.kt:109-113`.

## JSON

- Dates are `[year, month, day]` arrays, through one serde helper.
- Output may be compact: whitespace is masked.
- `/reports` answers the workbook in base64 under the xlsx content type (D-1-05).

## Observability

`tracing` and `tracing-subscriber` to stdout. The level comes from `LOGLEVEL` (default INFO). The legacy's logback pattern has an MDC `user` slot, but nothing ever sets it (`logback.xml:4` is the only reference). So **no caller email is logged**: that would add personal data the legacy never wrote. No secrets in logs.

## Test patterns

- **Test schema.** Use `#[sqlx::test(migrations = false)]` plus one fixture in `parity`. The fixture reads `src/main/resources/db/migration/V*.sql`, **sorts the files by version number** (1, 2, …, 12; never lexically), and runs each file with a raw, multi-statement execute. Every test gets its own database.
- **Parity replay.** The golden steps form one stateful scenario, so U-00 builds the replay this way:
  1. **Label binding.** The harness binds labels to UUIDs from the expected bodies and the list responses, using the binding rules ported from `capture.py`. `{{new-N}}` inputs get fresh UUIDs. Outputs are normalised against the bound map, never renumbered.
  2. **A harness manifest.** It lives in `crates/parity/` (the golden files are never edited) and records what the capture did not:
     - the job trigger points (B-01 ran between steps 097 and 098; B-02 ran at step 105);
     - the Slack signature variants per step (a wrong secret at 088, a stale timestamp at 089);
     - the owner unit of every step (exactly one per step; for example B-01's steps 098-100 belong to U-05).
  3. **The clock is pinned** (Europe/Amsterdam): to 2026-12-14 for a unit's replay, and **every step runs on 2026-12-15 in the full replay** (lead's decision, 2026-12-17: the DECODE steps 130+ were captured on that day after replaying steps 1-129 on it, so what they list of the lunches the recurrent job made is relative to it). Jobs are called directly through their functions; nothing waits for a cron.
  4. **Per-unit acceptance.** A unit is accepted on **its own steps**, whose prerequisite state is either already built or seeded by SQL the brief names. Steps that need a later unit are **deferred** and listed in the brief.
  5. **Full replay.** `chef-rs/crates/chef/tests/full_replay.rs` runs all 202 steps in one run through the real `chef::app` (the fake Keycloak, the SMTP sink, the signed Slack callbacks, the golden `index.html` as the SPA root) and is part of `verify.sh`. It was written at the end of step 3 (the unit replays judge each unit on its own steps before that).
- **Extra tests the golden data does not cover:**
  - cron next-fire tables in Europe/Amsterdam, including a DST week, for the default and capture expressions (Quartz numbers days 1 = SUN and allows `?`);
  - JWT edge cases: expired by 1 s, unverified email, `roles` not an array;
  - a December/January report (ISO weeks across the year);
  - names with accents and German ß (Kotlin `titlecase`);
  - seeded cascades for office and menu deletes with lunches at D-1, D0, D+1 and D+3;
  - first-login enrolment once lunches exist (R-1-17).
- **Fakes in process, no network:**
  - Keycloak: the harness mints tokens with a test RSA key and serves the JWKS on port 0;
  - SMTP: for **parity**, the harness runs a local SMTP sink: a minimal SMTP listener on port 0 inside the `parity` crate (`parity/src/doubles/smtp.rs`, raw tokio, no TLS: only "STARTTLS advertised and refused" is proven, the TLS success path is for the step 4 smoke test). The real lettre transport sends to it, and the harness compares the same fields as `golden/E-01`: from, to, subject, text, attachment name, MIME type and workbook cells (`parity.md`, Emails row, confirmed at gate 2). A `Mailer` fake that keeps the built message is allowed for unit tests only;
  - Slack: a raw-tokio fake (`parity/src/doubles/slack.rs`, like the other doubles) behind the configurable base URL (IMP-1-11), and three **JVM oracles that run the legacy's own code** (`oracle-slack.jsh`, `oracle-slack-client.jsh`, `oracle-mail.jsh`): the Rust code is tested against what the legacy answers, not against a reading of it.
- **Defects:** a test that reproduces a kept defect names it (`d_1_21_...`).

## Building in parallel

U-00 must deliver three things before anyone builds a second unit:
1. **One verify command**, `chef-rs/verify.sh`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`. It needs only `DATABASE_URL` pointing at a Postgres the tests may create databases on. Use one Postgres per session or CI job, because the sqlx test cleanup may drop other runs' databases.
2. **Tests that several sessions can run at once:** port 0, one database per test, no shared files written.
3. **CI** that runs the verify command on every pull request to `modernisation`, with a Postgres service container. It lives in `.github/workflows/chef-rs.yml`, scoped to `chef-rs/**` and `.modernisation/golden/**`. The legacy `main.yml` is left alone.

## Gold example

**U-01, offices** (accepted 2026-12-16; the brief, the report and the reviews are `.modernisation/briefs/U-01.md`). Copy these files: `chef-rs/crates/chef/src/{domain/office.rs, store/offices.rs, http/offices.rs}` and the tests `tests/offices.rs` and `tests/offices_replay.rs`. `store/cascade.rs` is the shared soft-delete cascade: U-02 reuses it for menus, and `cancel_attendances_of` in it is for the single-lunch delete of U-04. **U-02 (dishes, menus, menusWithDishesInfo; `.modernisation/briefs/U-02.md`) is the second copy**: it shows several statements with no transaction (`store/menus.rs` insert and update, `store/dishes.rs` delete) and a nested read (`store/menus_with_dishes.rs`).

Why it is a good example: it is small but has every ingredient of the others: auth, request bodies through the legacy gate, a parameter that can come from the query, soft delete, a transaction with a cross-table cascade, kept bugs, masks, a database failure, and a replay of its golden steps through the real app.

The rules, in the order the unit was built:
1. **The replay of your golden steps first, and see it fail** for the right reason (here: no routes, so every step differs or blocks). `Unit(U-xx)` through `chef::app` with `common::real_app` (fake Keycloak, schema fixture, shared clock) and a `before` hook that sets the clock to the capture day of the step.
2. **`domain`:** plain data, no serde, no framework. Request structs are in `domain::requests`. The JSON wire struct is in `http` (a derived struct fixes the key order); one that another route nests is `pub(crate)`, with private fields and a `From<&Domain>` in its own file (`DishJson`).
3. **`store`:** (a pure constructor of a domain value, `User::from_new`, lives in `domain`; a statement used by two store functions, one with a transaction and one without, is one private function generic over `sqlx::PgExecutor`, `insert_row` in `store/users.rs`.) One function per legacy service method, named like it; takes `&PgPool` and plain values, and "today" as an argument; answers `StoreError`; static SQL with the legacy `ORDER BY`; a private `FromRow` row struct; a transaction only where the legacy has one. **Where the legacy runs several statements with no transaction, copy them without one, in the legacy order, with the doc comment "no transaction", and add the rule-6 test that shows the earlier statements stay when a later one fails** (a trigger on the later table): adding a transaction "to be safe" is a change of behaviour and a human decision (`architecture.rs` keeps an allow-list of the store modules that have one: add yours by name in the same commit). Row structs stay private to their module; when a second store module needs one it is `pub(super)` and the brief says so, and at a third consumer the rows move to `store/rows.rs`. A store function may return domain values that contain others, built by the legacy's own queries (the N+1 reads are kept, no snapshot). A legacy text that no oracle pins (a Kotlin parameter-check message) is a constant beside its function, named in the brief as "not pinned".
4. **`http`:** (authorisation inside the handler: see the paragraph after rule 7.) The handler takes `State`, the guard, `LegacyParams`, `HeaderMap`, and the raw `Bytes` **last** (401 and 403 before any body is read, then the uuid 400, then the body gate); uses the shared helpers (`errors::{json_of, text, empty, not_found, invalid_uuid, store_failed}`, `decode::uuid_param`, `body::receive_request`, `requests::*`); does what the legacy route does and nothing else; one `routes()` with the full paths. Register it with your own lines in `http/mod.rs`.
5. **Kept bugs and quirks** (no `is_deleted` filter, a 500 on a count, the serialised exception) each have a test that names them. Logs carry a fixed label and no database message or personal data.
6. **Tests of your own** beyond the golden, in a database of their own (`#[sqlx::test]`), through the real app for the routes: the seeded cases the golden misses (the cascade at D-1, D0, D+1, D+3), a database failure per route (break the table **after** authenticating: `Principal` reads `users` first), the clock as the source of "today" (tested far from the machine's own date: 2099, for every route that reads "today"), **the transaction of every delete that has one** (a trigger that refuses the last statement, and the earlier ones rolled back), the body size, an unknown id on every route, and the order of the checks (the uuid before the body on every `PUT`).
7. **Break-it:** one change per rule path, see a test fail, undo it; count them in the report.
8. **A JVM oracle for a pure function** (U-03, `getUserNameFromEmail`): where a unit ports a function whose answer depends on the JDK (Unicode, locale), `tests/fixtures/jvm/oracle-<name>.jsh` runs the **legacy function** (the command is in its header: any JDK 25, `Europe/Amsterdam`, `en_NL`, the legacy install) and writes its answers to `jvm-oracle-<name>.json`; the Rust test replays every answer. When the data is a whole input space (every Unicode scalar), a sweep script and an ignored dump test compare the full range, and a test pins the toolchain's Unicode version so that a bump re-runs the sweep. Regenerate only if the legacy changes, and a human reads the diff.

**Authorisation inside the handler** (U-03, `http/users.rs`). Where the legacy wraps the whole route in `adminOnly`, use the `AdminOnly` guard. Where the legacy checks `isAdmin` or `mayManageUser` **inside** the handler, take `Principal` and check at the same point as the legacy, with `auth::require_admin(&principal)` or `auth::may_manage_user`: a guard would answer 403 before the uuid 400 and the body gate. The order of the checks (guard, uuid, ownership, body) is written in the handler's doc comment and tested per route. `Principal` only **reads** the user (`store::users::by_email`); a write such as `provision` is called from the handler of `GET /me` and nowhere else in `http` (`architecture.rs`).

Do not copy: the `apply_seed` helper of `tests/offices.rs` (specific) or the `/offices` stub in `common::guarded_routes()` (obsolete). Use `common::{running, Running, replay_through_app, seed_*, http_call}`, and add your unit to the `BUILT` slice in `tests/common/mod.rs` (one unit per line, `#[rustfmt::skip]` keeps it so); seed what the steps of the units you do not replay would have made with `common::Seed` and `replay_through_app_seeded` (the report shows the label as `seeded`); the `Response` rules of steps 3 and 4 (`user:normal`, `user:admin`) are `Failed: step 3 was not run` unless those steps are selected or the labels are pre-bound; use `uuid_in(prefix, n)` and `json_of` from `common`; a unit adds a seed to `common` only when a second test file needs it. Read the legacy line numbers you cite from the file itself.

Enforced by `architecture.rs`: `http` calls no pool method (`begin`, `acquire`, `execute`, `fetch_*`) and only listed store modules open a transaction. Not enforced and so a review rule: that a handler calls only the store functions the legacy route calls. The handlers of the five-route resources look alike on purpose (no macro: parity review reads them beside the Kotlin routes); what to check, per route: the body of a 400 (JSON for the offices `POST`, text for the others), the count check, the log label, the guard (`AdminOnlyWrites` or `Principal`).

**Running the tests:** `verify.sh` runs them with `--test-threads=4`. `#[sqlx::test]` draws every test pool from one master pool of 20: with more parallel tests than that allows (the default on a 10-core machine) a run can stall for 30 s. Use `-- --test-threads=4` for a bare `cargo test`.

# Context pack, layer 2: how we build

Read [`01-system.md`](01-system.md) first. The decisions behind this page:
- [ADR-001](decisions/ADR-001-what-is-the-same.md): what "the same" means, bugs kept;
- [ADR-002](decisions/ADR-002-target-shape-and-stack.md): shape, data, stack;
- [ADR-003](decisions/ADR-003-switch.md): double run;
- [ADR-004](decisions/ADR-004-safety-net.md): safety net.

## Target architecture

- One Rust backend: a drop-in replacement for the Kotlin/Ktor monolith. Same port, same env vars, same database, and it serves the same SPA build (`frontend/build`).
- Same PostgreSQL schema, frozen at Flyway V12. The backend never migrates and refuses to start if the latest applied version is not 12.
- The React SPA in `frontend/` is unchanged.
- One clock: the scheduler can be switched off by config, and Slack and SMTP base URLs can be pointed at stubs (ADR-003).

## Repository layout

```
rust/                    Cargo workspace (the only place new code is written; guard allowPaths)
  Cargo.toml             workspace, pinned versions; Cargo.lock committed
  chef/                  the backend binary crate
    src/main.rs          startup: config, DB pool, V12 check, scheduler, router
    src/config.rs        legacy application.conf keys and env vars, same names and defaults
    src/http/            axum routers, one file per module (dishes.rs, offices.rs, ...)
    src/service/         business logic, one file per module, plain functions over a sqlx executor (pool, connection or transaction)
    src/db/              SQL rows and queries (sqlx), no ORM
    src/auth.rs          Keycloak JWKS verification, ChefPrincipal
    src/errors.rs        error responses, legacy texts and templates
    src/jobs/            the three jobs (recurrent, report, slack), Quartz cron parsing
    src/integrations/    slack.rs, mail.rs (switchable base URLs)
```

The module boundaries follow `modules/M-01..M-12`, where a module has that layer. `http` calls `service`, and `service` calls `db`, never the other way round. `jobs` call services, and `integrations` are called by services and jobs.

### Table ownership

| Table | Owner |
|---|---|
| `offices` | M-03 |
| `dishes` | M-04 |
| `menus`, `dishes_on_menus` | M-05 |
| `schedules` | M-06 |
| `recurrent_schedules` | M-07 |
| `users` | M-02 |
| `attendances` | M-08 |
| `external_attendances` | M-09 |

- **Writes:** only the owner's `db` code writes a table. Its service functions take a sqlx executor (`&mut PgConnection` or a transaction), so a caller can hold **one transaction across modules exactly where the legacy does**: office, menu, schedule and user deletes, and first-login provisioning. Where the legacy has no transaction, the caller passes the pool and gets none (D-03). Example: deleting a dish (M-04) calls M-05's "delete the links of a dish" first, then soft-deletes the dish, without a transaction (`DishesService.kt:74-83`).
- **Joined reads:** queries that join several modules' tables live in the module that serves them, with the legacy SQL shape: report (M-10), who's joining (M-09), menus with dishes (M-05), Slack open lunches (M-11).

## Standards and naming

- Rust stable, edition 2024. `cargo fmt` and `cargo clippy -- -D warnings` must be clean.
- Use the legacy names for JSON fields (camelCase, through serde `rename_all`), tables and columns. Rust identifiers are snake_case.
- Dates: `chrono::NaiveDate` for the business date. On the wire it is serialised as a `[y,m,d]` array, never ISO, except where a legacy endpoint returns ISO.
- "Today" comes from an injectable clock (RK-06), in the zone the legacy uses for that path: the JVM zone for jobs and most endpoints, `Europe/Amsterdam` for Slack.
- Config: env vars only, the same names as the legacy, with the defaults of `application.conf` coded in. No HOCON library (ADR-002). New keys are added only when an ADR asks for one, for example the Slack and SMTP stub URLs for the double run.
- Config, secrets and personal data never go in code or golden data.
- "Today": an injectable clock. `CHEF_FIXED_TODAY` is honoured only in the `test-clock` build feature, never in the release binary.
- Responses: set every header explicitly, as the golden files show. Do not use axum's `Json` extractor (its 415 and 422 rejections run before auth): read `Bytes`, check auth, then deserialise. Auth goes on `route_layer`, so unknown paths fall through to the SPA. No CORS layer from tower-http (it adds `vary`).

## Error handling

- Status codes, `Content-Type` and bodies are exactly those of the legacy (ADR-001), including the raw framework texts. Those are kept as templates in `errors.rs`, each citing the golden case it reproduces.
- Exceptions the legacy does not handle (D-02) are reproduced as the legacy answers them; U-11 settles this.

## Observability

- Log with `tracing` to stdout, in the same events as the legacy where the legacy logs a business fact. Example: "Lunchbot should send a total of N messages", which the capture scripts detect.
- Never log tokens. Log emails at debug only (decision 2026-12-03).

## Tests

- **Parity first:** every unit starts from its golden datasets. The parity test is written (and fails) before the code.
- **Parity suite** (U-00), in `.modernisation/golden/parity/`, outside `rust/` and allowed by the guard. It replays **the whole golden sequence in order** on one local database: the cases of migrated units go to Rust, all the others to the legacy (mixed replay). This gives each unit its preconditions, and it proves the legacy reads what Rust writes (ADR-004). It normalises with the same code as `golden/capture/capture.py`, compares header names case-insensitively, and compares tied rows as a multiset. The suite must pass at 100% with every case sent to the legacy before it counts.
- **Probe cases** (U-00), captured from the local legacy before the pilot:
  - an unknown route and the SPA fallback, a wrong method, HEAD, a trailing slash;
  - no token, a bad token, and 403 on dish PUT and DELETE;
  - malformed and over-long dish bodies, invalid and unusual UUIDs, unknown JSON fields;
  - JWT expiry leeway.
  - Command, once U-00 exists: `python3 -I .modernisation/golden/parity/run_parity.py --target http://localhost:8090 [--only A-27,A-28]`. Write it into `parity.md` at the same time.
- Unit tests in Rust (`cargo test`) for pure logic: Quartz cron parsing, week numbers, error templates, Slack signatures.
- The database for tests is the local golden Postgres, created by the legacy's own Flyway (`golden/capture/run_capture.sh`), never production. Builds use the committed sqlx offline data (`SQLX_OFFLINE=true`); `cargo sqlx prepare` is the only sqlx-cli command allowed.

## Gold example

(To fill after the pilot U-01 is accepted: the brief, the module layout, one route, one service and one parity test, as the model every later unit copies.)

# Hardening (step 4, part "harden")

- **Date:** 2026-12-17. **Owner:** Matheo Brise; the agents' review (solo run, no independent human review).
- **Scope:** the Rust service `chef-rs` at `8d6cb63` (gate 3) plus this branch's two fixes; its packaging (`chef-rs/Dockerfile`, branch `switch/switch`); the frontend's production dependencies (the frontend code is the legacy's and is unchanged).
- **Rule of the part:** a finding is fixed here **only if it does not change observable behaviour**; anything else is logged for after go-live (known defect, `improvement-backlog.md`) or needs a documented exception signed by the decider (ADR-001: no fix before go-live without one).
- **Evidence kept:** the scans were run by the preparers on 2026-12-17 on the lead's machine; their outputs are **not kept in the repository** (re-run them: the commands are in the Method line and in `handover/parity-suite.md`).
- **Method:** (1) dependency scan: `cargo audit` 0.23.0 against the RustSec database (cloned 2026-12-17) and `npm audit --omit=dev` on `frontend/`; (2) an independent read-only review by the `modernise-reviewer` agent of authentication, authorisation (every route of the legacy against every route of the service), input validation, secrets and configuration, logging, packaging, headers and CORS; (3) the existing guarantees: static SQL and the layer rules (`tests/architecture.rs`), `unsafe_code = "forbid"`, one crypto provider (aws-lc-rs, no `ring`, `openssl` or `native-tls` in the service tree, checked by `verify.sh`). The built-in `/security-review` was not run: it reviews a pending diff, and this part is a review of the whole service.

## Result

**No high-severity finding. No route with a weaker guard than the legacy's.** Two things were fixed; the rest is accepted or goes to the first release after go-live.

## Dependencies

| Scan | Result | Disposition |
|---|---|---|
| `cargo audit` before | **5 advisories on `lettre 0.11.24`** (RUSTSEC-2026-0665 path traversal in `FileTransport`, -0666 quadratic CRLF conversion, -0667 wasm32 MIME boundaries, -0668 CR/LF in custom header names, -0669 line breaks in SMTP command arguments), all patched in 0.11.26, published 2026-12-09 | **fixed**: `lettre =0.11.26` (`Cargo.toml`, `Cargo.lock`: only that crate moved). None was reachable here (no `FileTransport`, no wasm, no custom header, recipients and text come from the configuration and `parse_recipients` refuses line breaks), but the patch release is a one-line change and `tests/mail.rs` (the oracle of the legacy's mailer) still passes. This **reverses** the choice of 0.11.24 made at U-08 for its age: 0.11.26 was already out (2026-12-09) and was the patched one. The U-08 report and the ADR-002 amendment 3 text name 0.11.24: this file and the amended ADR line are the current record. |
| `cargo audit` after | **0 vulnerabilities**, 2 warnings: `chrono 0.4.46` (RUSTSEC-2026-0543) and `chrono-tz 0.10.4` (RUSTSEC-2026-0555), **unmaintained, no fix available** | accepted for go-live (the whole service and its tests are written on them; the Quartz and ISO-week behaviour is proven against the JVM); replacement is `IMP-1-24`. |
| `npm audit --omit=dev` (`frontend/`) | **0 vulnerabilities** | none |
| The service tree | one TLS stack (rustls with aws-lc-rs); `ring` is in `Cargo.lock` but not in `cargo tree -p chef -e normal`; two `base64` and two `syn` majors coexist (duplicates, not a risk) | none |

`cargo audit` is not part of CI yet (`IMP-1-24`): run it by hand before each deployment until it is (`cargo audit --db <clone of advisory-db> --no-fetch`).

## Authentication (the Keycloak token)

Held up under review: an allow-list of algorithms (RS256/384/512, ES256/384), the header's `alg` must equal the key's, so `alg: none` and HS256 key confusion are impossible (the key is built only from the JWK's RSA or EC components); `jku`, `x5u`, `jwk` and `crit` are never read; issuer is an exact match and the audience must contain the client id; `exp` is required (ADR-002 amendment 2: stricter than java-jwt), `nbf` and `iat` must not be in the future (no leeway), the clock is the injected one; `email_verified` must be the JSON `true`; roles come from the flat `roles` claim and anything nested fails closed; a token with an unknown `kid` is 401; the bearer parsing is strict; no token is logged. The realm signs with **RS256, RSA 2048 bits** (Q-1-14, answered 2026-12-17), which the service verifies.

## Authorisation parity

The reviewer built the table of every route of `Application.kt` and `routes/*.kt` against every `routes()` of `chef-rs/crates/chef/src/http/`: **0 routes missing, 0 extra, 0 weaker**. Guards are equal on each row: anonymous (`/health-check`, the SPA, `POST /slack` signed in the handler), `authenticate` (the `*Info` views, `/me`, the attendance routes), `authenticate` + a check inside the handler (`/users` family, `POST` and `PUT /attendances`), `adminOnlyWrites` (offices, dishes, menus, schedules, recurrent schedules: a read for anyone signed in, the rest for admins) and `adminOnly` (`/reports`). The order is the legacy's (the guard before the body on the admin routes). `HEAD` is routed to nothing, so it cannot bypass a guard. The golden scenario (202 steps) proves the statuses of each.

## Input validation and injection

- **SQL:** every statement of `store/` is a literal with bound parameters; `tests/architecture.rs` forbids `format!` and `concat!` there. No injection path.
- **The Slack callback:** an empty secret rejects everything; both headers are required; a 300 s window; HMAC-SHA256 over `v0:<ts>:<body>` compared in constant time (a length mismatch returns early, the length is public); failures are an empty 401. Replay inside the 300 s window is possible, as in the legacy and in Slack's own scheme; the effect is idempotent (the attendance is set to a fixed value).
- **The workbook:** cells are written as strings (`write_string`), never as formulas: a name starting with `=`, `+`, `-` or `@` is not evaluated (as POI's `setCellValue(String)`).
- **The mail:** recipients come from the configuration only, are parsed by `parse_recipients` and by `lettre` (which refuses CR/LF); subject and text are fixed: no header injection path.
- **Body size:** `DefaultBodyLimit::disable()` (the legacy reads any size too); see F-7.

## Secrets and configuration

- **Fixed (F-9):** `Config` and its parts derived `Debug`, so a `{:?}`, a `dbg!` or a log line added later would have printed the database password, the mail key (also the SMTP user), the Slack token and the signing secret. `DatabaseConfig`, `MailerConfig` and `SlackBotConfig` now have a manual `Debug` that prints `<redacted>`; a test (`config::tests::debug_never_prints_a_secret`) fails if a secret appears. Nothing logged a config before (no `{:?}` of one in `src`, `AppState` is not `Debug`); this closes the door for later. No observable change.
- No secret in the repository, in the image's layers (`ARG REACT_APP_*` are public by design and exist only in the build stage) or in the logs. `frontend/.env` (tracked) holds only the three `REACT_APP_*` names with localhost values.
- The environment variables are the legacy's, names unchanged; `MAILPACE_API_KEY` is required at start.

## Logging

The HTTP convention holds: no caller email, no token, database failures logged with a fixed label. The jobs log colleagues' emails ("No Slack match for {email}", the sync's "marked {email}"): the legacy logs the same text (`LunchReminderService.kt:54,60,97`), so this is parity; `IMP-1-27` proposes the user uuid instead.

## Packaging (`chef-rs/Dockerfile`, branch `switch/switch`)

Multi-stage; the final image is `debian:bookworm-slim` with a non-root user (uid 10001); built with `--locked`; listens on `0.0.0.0:$PORT`; no secret in a layer. **Applied on `switch/switch`:** a `chef-rs/Dockerfile.dockerignore` (`target`, `node_modules`, `.git`, local env files: the build context is the repository root and a local `chef-rs/target/` is tens of gigabytes; a plain `.dockerignore` at the root is outside what the guard allows, so the lead adds it by hand if the platform's builder does not read `Dockerfile.dockerignore`). **Open:** base images are pinned by tag, not digest; no `HEALTHCHECK` (the image has no `curl`; Clever Cloud probes the port; `/health-check` exists for it). Verified: the image builds (`docker build` on a clean `git archive` of the branch): see `runbook/switch.md` section E for what was and was not run.

## Findings table

| # | Sev | Area | Finding | Changes behaviour? | Disposition |
|---|---|---|---|---|---|
| F-3 | medium | mail | `Tls::Opportunistic`: if the relay does not advertise STARTTLS (or an attacker strips it), the session is plain and `AUTH LOGIN` sends `MAILPACE_API_KEY` in clear. **The legacy does exactly the same** (proven by the oracle) | yes, in the failure case | kept for parity; **post-go-live**: `Tls::Required` on 587 (`IMP-1-21`). The TLS success path is for the step 4 smoke test |
| F-4 | medium | auth | The JWKS client (`reqwest::Client::new()`) has no timeout (the legacy code sets none, `Application.kt:109-113`; the JWKS library's own default was not checked); the fetch runs under a lock: a hung JWKS endpoint blocks every request that needs an uncached key (cached keys keep working, 24 h) | only when the endpoint hangs | **decision needed**: a 10 s timeout changes a hang into a 500; it is a behaviour change in a failure case, so by ADR-001 it needs a documented exception signed by the decider, else it waits for after go-live (`IMP-1-22`) |
| F-5 | low | auth | An unauthenticated caller can spend the JWKS refetch budget (10 tokens, 1 per minute) with random `kid`s, then an uncached legitimate key gets a 500 until it refills. Parity with the legacy (`jwks-rsa` `rateLimited(10, 1, MINUTES)`) | n/a | accepted; `IMP-1-22` (negative cache, edge rate limit) |
| F-7 | low | input | No body limit: a signed-in caller (or `POST /slack`, before the signature) can send a large body, buffered in memory; the legacy is unbounded too but has a JVM heap cap, axum's default of 2 MiB is disabled for parity | only above the limit | accepted; `IMP-1-23` (a 1-2 MiB cap or a limit at the platform edge) |
| F-8 | low | input | JSON nested deeper than 64 levels is refused (Jackson: 1000): the safe direction | only for pathological bodies | already an accepted difference (gate 3, point 6) |
| F-10 | low | logs | Job logs carry colleagues' emails (parity) | log text only | accepted; `IMP-1-27` |
| F-12 | info | errors | Database messages are returned in 400 and 500 bodies, as in the legacy (D-1-11); sqlx's text omits pgjdbc's `Detail: Key (...)=(...)`, so the Rust service leaks less | yes | **post-go-live** (D-1-11): a generic body, details only in logs |
| F-16 | info | headers | No security headers (`Strict-Transport-Security`, `X-Content-Type-Options`, `X-Frame-Options`/CSP `frame-ancestors`, `Referrer-Policy`, CSP), as in the legacy; TLS ends at the Clever Cloud proxy | yes (adds headers) | **post-go-live**, `IMP-1-25` (check that a CSP does not break the Keycloak redirect) |
| F-17 | info | CORS | `Access-Control-Allow-Origin: *`, no credentials: reproduced from the legacy (golden `CORS`). The API uses a bearer header, no cookie: not a CSRF risk | no | none for go-live |
| F-18 | info | kept defects | Security-relevant kept defects, to fix first after go-live: **D-1-14** (any signed-in user reads another's attendances and sets any guest count), **D-1-17** (a deleted user can still sign in), **D-1-11** (database messages in bodies), **D-1-18** (logout does not end the Keycloak session) | yes | first improvement release (`known-defects.md` is that backlog; ADR-001) |
| F-2 | medium | packaging | No `.dockerignore`; images pinned by tag | no | `Dockerfile.dockerignore` added on `switch/switch`; digests `IMP-1-26` |

(F-1, F-6, F-11, F-13 to F-15: no action or not a finding; the reviewer's numbering is kept. F-13 workbook formulas, F-14 mail headers, F-15 SQL are in the sections above.)

## Checklist

- [x] Dependency and vulnerability scan: Rust (0 vulnerabilities after one fix, 2 unmaintained warnings) and frontend production dependencies (0).
- [x] Secrets and configuration review: one fix (redacted `Debug`).
- [x] Authentication and authorisation parity against the legacy's routes: 0 differences.
- [x] Input validation: static SQL, the signed callback, workbook and mail paths.
- [x] Logging against `02-build.md`: the convention holds (emails in job logs: parity).
- [x] Packaging reviewed; `.dockerignore` added.
- [ ] **Performance against a baseline:** none was given (no figure from the legacy in production); not measured. The service is a single process on tokio; `sqlx`'s pool size is `POSTGRES_MAX_POOL_SIZE` as the legacy's.
- [ ] **Open for the decider:** F-4 (the JWKS timeout) needs a yes or no.

## Not checked

`cargo audit` only knows the advisories published by 2026-12-17; the lockfile's 299 crates were not individually assessed for maintenance beyond what the scan reports; no fuzzing of the query, path or percent decoding; the production platform's TLS and HSTS; the production Keycloak configuration; database account permissions; runtime behaviour on Clever Cloud.

# Delivery backlog

**Assignment confirmed by the lead, Matheo Brise, on 2026-12-14.** In this solo run every unit is owned by Matheo Brise and reviewed by agents only. That is an independence gap, stated at every gate.

Kept by the lead. It says what the units are, in which order, and who owns and reviews each one. It does not say how far a unit is: that is in the unit's own file (`briefs/<unit>.md`), and `/modernise status` reads it from there. So this file changes when the plan changes, not when work moves.

Target: Rust in `chef-rs/`, the same shape, a shared database and the frontend unchanged (ADR-002). Paths: `api/` = `src/main/com/lunatech/chef/api/`, `fe/` = `frontend/src/`.

| Unit | What | Interfaces | Golden data | Size | Risk | Depends on | Wave | Owner | Reviewer |
|---|---|---|---|---|---|---|---|---|---|
| U-00a | **Skeleton and platform.** Cargo workspace (`chef` library plus binary, `parity` dev crate stub), pinned toolchain and crates, lints. Configuration with the legacy environment names and their required-or-default rules. CORS as Ktor (custom middleware, `golden/CORS`). Unhandled-error shape (status plus message, as the Ktor engine does). Injected `Clock`. DB pool (5-minute max lifetime). Health check. SPA serving with `chef-rs/frontend/` copied from tracked files only. V12 startup check (B-04). Architecture test. `verify.sh`. CI | A-01, A-19, B-04 (retired: replaced by the read-only V12 startup check), I-05 | `golden/A-01`, `golden/CORS` | M | medium | none | 0 | Matheo Brise | agent only (solo, gap) |
| U-00c | **Auth core.** Keycloak JWKS verifier (java-jwt rules; `iss` and `aud` required; `exp` required, an accepted difference; leeway 0; `nbf` and `iat`; the JWK algorithm whitelist RS256/384/512 and ES256/384; the JWKS cache and its rate bucket of 10 refilling 1 per minute; a fetch failure gives 500 `Failed to resolve a JWT signing key from the JWK provider`). Principal `{email, is_admin, user}`, with the user looked up by exact email (no `is_deleted` filter, no cache; a database failure gives an empty 401). Guards `adminOnlyWrites`, `adminOnly`, `may_manage_user`, per route. 401, 403 and 404 helpers. Ktor Authorization-header grammar | I-01 (and the auth part of every A-*) | the A-03 anonymous and unverified 401 shapes and CORS step 127 on a test-only route; JWT cases from `KeycloakJwtAuthTest.kt` and `KeycloakAuthTest.kt` | M | high | U-00a | 0 | Matheo Brise | agent only (solo, gap) |
| U-00d1 | **Scalar decoders and parameters.** JDK 25 `UUID.fromString` and `toUUIDOrNull`; strict `LocalDate.parse` for query values; Kotlin `toInt` (`Integer.parseInt`); Netty query parsing (case-insensitive names, `+`, `;`, empty values, the first value wins, a bad `%` gives 400 before authentication on every call that matches a route, and 404/405 otherwise (DECODE 165, 169-178), invalid UTF-8 becomes U+FFFD); query parameters overriding path parameters; the routing edge: a bad `%` in the path is a 400 before routing, path segments decoded as Ktor's `decodeURLPart`, HEAD never routed, no `Allow` header (DECODE 179-202: also empty path segments skipped, a trailing slash kept). JVM oracle kinds `uuid_fromString`, `localdate_parse`, `kotlin_toInt`, `netty_query` | none (shared by every A-* with parameters) | `jvm-oracle.json` (those kinds); `golden/DECODE` 147-165 and 169-202 (statuses and decoded values) | M | high | U-00a, U-00c | 0 | Matheo Brise | agent only (solo, gap) |
| U-00d2a | **Receive gate and JSON tokenizer.** The Ktor receive gate (`RequestConverter.kt`, `JacksonConverter.kt`): Content-Type parsed as Ktor parses it (the last list item, the first `charset`, a malformed header gives 400, the type compared without case); the charset chooses the path: the Unicode set and US-ASCII go to Jackson's byte parser (read as UTF-8, a BOM skipped from 4 bytes; UTF-16/32 detection is outside the signed boundary), ISO-8859-1 and its aliases to the Reader parser (no BOM skip), an unknown name falls back to UTF-8; empty and `null` bodies give 400. A hand-written tokenizer with Jackson's lexical rules (no comments, leading zeros, `+`, NaN, trailing comma; the 1000-digit number limit), UTF-8 checked per string token only, stopping after the root value. The String reader and `NewOffice`, `UpdatedOffice`. JVM oracle kinds `ktor_content_type`, `charset_for_name`, and `jackson` on raw bytes and on the Latin-1 path | none (shared by every A-* with a body) | `jvm-oracle.json` (those kinds, extended from the U-00d2 brief review); `golden/DECODE` 130-146 and 166-168 (statuses, and the decoded `city` against 143 and 145) | M | high | U-00d1 | 0 | Matheo Brise | agent only (solo, gap) |
| U-00d2b | **Body readers and request types.** Readers with Jackson's coercions and the Kotlin module's rules: Boolean, Int, UUID (Jackson's lenient base64 at 22 and 24 characters, exactly 36 characters otherwise), LocalDate (jsr310: `T` at index 10, arrays, epoch days), `List<UUID>` with null elements; a missing or `null` primitive without a default is `0`/`false`. The other 13 request types as plain structs in `domain::requests`, `JavaLocalDate` in `domain::dates` | none (shared by every A-* with a body) | `jvm-oracle.json` kind `jackson` (the remaining cases, extended) | M | high | U-00d2a | 0 | Matheo Brise | agent only (solo, gap) |
| U-00b1a | **Replay scenario and manifest** (`crates/parity`, no server). The scenario loader: 202 steps in order, every recorded request form (`body`, `rawBody`, `rawBodyLatin1`, `headers`, `pathEncoding`, observe steps, workbook bodies, absent-header nulls). The `Labels` port (UUID and date normalisation, `D±n`, `{{new-N}}` by first appearance, `resolve` and `norm`). The manifest (data, `crates/parity/manifest.json`): exactly one owner per step by the route rule (below) plus `requires`; the bind rules (learn queries lazy and dependency-ordered, row labels, response labels, bound before the step is normalised); synthetic labels; job trigger points; Slack variants and body encoding; per-step signed-mask annotations and the accepted differences (DECODE 177-178). Proven statically on all 202 steps (owners, labels bound before use, 37 rule-bound, 4 synthetic inputs, 3 discovered unknowns), by the round trip, and by the bind selectors on hand-made rows | none (harness for all) | all, as data; no replay yet | M | high | U-00a, U-00c, U-00d1, U-00d2a, U-00d2b | 0 | Matheo Brise | agent only (solo, gap) |
| U-00b1b | **Replay client and comparison** (`crates/parity`, in memory). The raw HTTP/1.1 client (exact target, headers and body bytes; Content-Length, chunked or close-delimited responses; HEAD; a transport failure is an outcome). Request building in both of the capture's forms (urllib for steps 1-129, `http.client` for the raw steps), the Slack wire body (Python `quote`) and signature from the caller's clock. The comparison of an expected step with an actual response: status, content type by main type (also for a masked 400), body, recorded headers, CORS headers as a set, the date form (`[y,m,d]` against text), the signed masks with exact definitions, and the Outcome and report types (`Matched`, `MatchedMasked`, `AcceptedDifference`, `Differs`, `Failed`, `Deferred`, `Blocked`). Proven on every golden expected against itself and against a mutation of each field, and the client against an in-process server | none (harness for all) | all, as a comparison | M | high | U-00b1a | 0 | Matheo Brise | agent only (solo, gap) |
| U-00b1c | **Replay loop and live proof** (`crates/parity`). Selection (`Unit`, `Steps`, `All`); the walk visits every step up to the last selected one, so a bind rule anchored at a deferred step still runs at its position; lazy, transitive binding; `Tokens`, `Hooks` (seeding with a label binder, triggers, observe, workbook) and a clock; the V1..V12 schema fixture moved out of `tests/common` (returning a `Result`); the guarded test routes of U-00c moved to `tests/common`; a `parity` dev-dependency for `chef`. Proven on A-01, CORS 122-129 and the A-03 anonymous steps through the real app | none (harness for all) | all, as a replay engine; proven on `golden/A-01`, `golden/CORS` and the A-03 anonymous steps (U-00a, U-00c) | M | high | U-00b1b | 0 | Matheo Brise | agent only (solo, gap) |
| U-00b2 | **Parity test doubles** (`crates/parity`; hooks into U-00b1b's seams for observe steps, workbook bodies and tokens). Fake Keycloak (a test RSA key, a token per golden actor, JWKS on port 0); a local SMTP sink on port 0 recording the message fields of `golden/E-01`; the workbook cell dump (`zip` + `quick-xml`, as `capture.py` `dump_xlsx`) | none (harness for all) | the doubles proven on their own: the workbook dump against the cells of `golden/A-18` and `golden/E-01`; the SMTP sink with a raw SMTP client against the E-01 fields; the Keycloak fake through U-00c's verifier. **The fake Slack moved to U-09 (lead, 2026-12-16): no golden step reaches the Slack client** | M | medium | U-00b1c | 0 | Matheo Brise | agent only (solo, gap) |
| U-01 | **Pilot: offices.** CRUD with soft delete and the cascade to future lunches (R-1-13). Becomes the gold example | A-04, S-06 | `golden/A-04`, plus A-03 step 007 (anonymous `/offices`) and seeded cascade tests | S | low | U-00a, U-00b, U-00c, U-00d1, U-00d2 | 0 | Matheo Brise (lead at the keyboard) | agent only (solo, gap) |
| U-02 | **Catalogue: dishes and menus.** CRUD, partial-update defaults (D-1-12), dish delete removing it from menus, the "menus with dishes" views | A-05, A-06, A-07, S-07, S-08 | `golden/A-05..A-07` | M | low | U-01 | 1 | Matheo Brise | agent only (solo, gap) |
| U-03 | **Users and provisioning.** `/me` with first-login enrolment (R-1-17, D-1-10, D-1-17) and the `/users` CRUD with its authorisation | A-03, A-17, S-01, S-02, S-05, S-10, S-12 | `golden/A-03` (except steps 007, 008, 010, 011), `golden/A-17`, and a seeded first-login enrolment test | M | medium | U-00a, U-00b, U-00c, U-00d1, U-00d2 | 1 | Matheo Brise | agent only (solo, gap) |
| U-04 | **Lunches: schedules and recurrent schedules.** CRUD. Enrolling all users when a lunch is planned (R-1-01). Guest row. Cascades. The "with menus" views | A-08, A-09, A-11, A-12, S-09 | `golden/A-08`, `A-09`, `A-11`, `A-12` | L | medium | U-01, U-02, U-03 | 2 | Matheo Brise | agent only (solo, gap) |
| U-05 | **Recurrent schedules job.** Quartz cron semantics in Europe/Amsterdam; window (today, today+7]; D-1-09, D-1-19, D-1-13 | B-01 | `golden/B-01` | S | medium | U-04 | 3 | Matheo Brise | agent only (solo, gap) |
| U-06 | **Attendance and guests.** Answering (R-1-03, own or admin), the user's list (R-1-02), "who is joining", guest counts (D-1-14) | A-10, A-13, A-14, A-15, A-16, S-03, S-04 | `golden/A-10`, `A-13..A-16` | M | medium | U-03, U-04 | 3 | Matheo Brise | agent only (solo, gap) |
| U-07 | **Monthly report workbook and download.** Exact cells and sheet names, ISO weeks, D-1-07, D-1-08, D-1-20, D-1-21, base64 body (D-1-05) | A-18, F-01, E-04, S-11 | `golden/A-18` | M | high | U-06 | 4 | Matheo Brise | agent only (solo, gap) |
| U-08 | **Monthly report email.** Cron on the 1st at 02:00, previous month, the exact email fields and attachment type (D-1-06) | B-02, E-01, I-04 | `golden/E-01` | S | high | U-07 | 5 | Matheo Brise | agent only (solo, gap) |
| U-09 | **Slack reminders and callbacks.** Reminder selection and messages, the inactive sync (D-1-15, D-1-16), signed callbacks, a configurable base URL (IMP-1-11), **and the fake Slack of the parity harness** (the three calls of `SlackApiClient.kt`: `users.list`, `conversations.open`, `chat.postMessage`; moved from U-00b2) | A-02, B-03, E-02, E-03, I-02, I-03 | `golden/A-02`. Outbound: accepted gap, reference `SlackMessagesTest` and `LunchReminderServiceTest` | M | high | U-03, U-06 | 4 | Matheo Brise | agent only (solo, gap) |

**`golden/DECODE` (steps 130-202).** U-00d1, U-00d2a and U-00d2b prove the statuses and the decoded values. The full 200 bodies and effects are compared by the units that own the routes: U-01 (130-146, 157-159, 165-169, and those of 172-202 on `/offices`, offices); U-00a (170-171 and those of 172-202 on `/health-check`, `/` and other SPA paths, through U-00d1's rules); steps of 172-202 without a 200 body are proven in full by U-00d1, U-04 (147-156, `schedulesWithMenusInfo`), U-07 (160-164, `/reports`). **177-178 are an accepted difference** (`parity.md`, input boundary: non-ASCII parameter names): a replay compares them as such, not as a match.

**Golden steps owned outside their interface folder.** The anonymous 401 steps of A-03 go to the unit that owns each route: 007 → U-01, 008 → U-04, 009 → U-03, 010 → U-07, 011 → U-06. Steps whose state needs a later unit are **deferred** and listed in each brief:
- U-04's steps 101-104 and 113 need B-01 (U-05), and so do its DECODE steps 147, 148, 151, 155 and 156 (their answers list the lunches the job makes; added after U-04, `shared/manifest-u04`). Steps 098-100 are B-01's own steps, owned by U-05;
- U-06's step 091 needs the Slack answers (U-09);
- U-06's steps 114 and 120 need B-01.

The full 202-step replay is `chef-rs/crates/chef/tests/full_replay.rs`, part of `verify.sh` and of the gate 3 evidence (`context/02-build.md`).

**Waves.** Wave 0 is the harness and the pilot, built together. A unit is in wave N when everything it depends on is in an earlier wave. Units of the same wave can be built at the same time by different people. Nobody starts a unit before its dependencies are accepted on the base branch.

| Wave | Units |
|---|---|
| 0 | U-00a, U-00c, U-00d1, U-00d2a, U-00d2b, U-00b1a, U-00b1b, U-00b1c, U-00b2, U-01 (in this order) |
| 1 | U-02, U-03 |
| 2 | U-04 |
| 3 | U-05, U-06 |
| 4 | U-07, U-09 |
| 5 | U-08 |

**Coverage.** All 45 inventory items are in exactly one unit:
- S-01..S-12 → U-01 (S-06), U-02 (S-07, S-08), U-03 (S-01, S-02, S-05, S-10, S-12), U-04 (S-09), U-06 (S-03, S-04), U-07 (S-11);
- A-01..A-19 → U-00a (A-01, A-19), U-01 (A-04), U-02 (A-05..A-07), U-03 (A-03, A-17), U-04 (A-08, A-09, A-11, A-12), U-06 (A-10, A-13..A-16), U-07 (A-18), U-09 (A-02);
- B-01 → U-05; B-02 → U-08; B-03 → U-09; B-04 → U-00a;
- F-01 → U-07;
- I-01 → U-00c; I-05 → U-00a; I-02, I-03 → U-09; I-04 → U-08;
- E-01 → U-08; E-02, E-03 → U-09; E-04 → U-07.

**Legacy paths per unit:**
- **U-00a** (U-00b reads only `.modernisation/golden/` and `src/main/resources/db/migration/`):
  - backend: `Application.kt`, `auth/`, `config/`, `persistence/Database.kt`, `DBEvolution.kt`, `persistence/schemas/Utils.kt`, `routes/HealthCheck.kt`, `routes/RouteUtils.kt`;
  - each unit owns the `domain/` and `persistence/schemas/` files of its own entities (for example U-01 owns `domain/Office.kt` and `schemas/Offices.kt`). Entities shared by several units go to the first unit that needs them, in wave order;
  - build and resources: `src/main/resources/`, `build.gradle.kts`, `docker-compose.yml`, `dockerdev/`;
  - frontend: `frontend/` (copied unchanged).
- **U-01:** `routes/Offices.kt`, `OfficesService.kt`. U-01 also builds the **shared soft-delete cascade helper**, which U-02 reuses for menus (`MenusService.kt:117-163` copies `OfficesService.kt:60-106`).
- **U-02:** `routes/Dishes.kt`, `Menus.kt`, `MenusWithDishesInfo.kt`; services `Dishes*`, `Menus*`.
- **U-03:** `routes/Me.kt`, `Users.kt`, `UsersService.kt`.
- **U-04:**
  - routes: `Schedules.kt`, `SchedulesWithMenusInfo.kt`, `RecurrentSchedules.kt`, `RecurrentSchedulesWithMenusInfo.kt`;
  - services: `SchedulesService.kt`, `SchedulesWithMenuInfoService.kt`, `RecurrentSchedules*Service.kt`, and `AttendancesService.insertAttendanceAllUsers`, `ExternalAttendancesService.insert`.
- **U-05:** `schedulers/recurrentschedules/`.
- **U-06:**
  - routes: `Attendances.kt`, `AttendancesWithScheduleInfo.kt`, `ExternalAttendances*.kt`, `SchedulesWithAttendanceInfo.kt`;
  - services: `Attendances*Service.kt` (except `ForSlackbot`), `ExternalAttendances*Service.kt`, `SchedulesWithAttendanceInfoService.kt`.
- **U-07:** `routes/Reports.kt`, `ReportService.kt`, `ExcelService.kt`.
- **U-08:** `schedulers/monthlyreports/`.
- **U-09:** `slackbot/`, `schedulers/slackbot/`, `routes/SlackInteraction.kt`, `AttendancesForSlackbotService.kt`.

The frontend is copied once, by U-00a. Each unit owns the screen walk-through of its screens (the gap accepted at gate 1).

- **Split files:** `AttendancesService.kt` and `ExternalAttendancesService.kt` serve two units. U-04 owns the inserts made at planning; U-06 owns answering and updates.
- **Read-only references, not migrated:**
  - `src/test/kotlin/` (legacy tests: the per-unit reference, especially `SlackMessagesTest` and `LunchReminderServiceTest` for U-09);
  - `requests/*.http`;
  - `README.md`, `CONTRIBUTING.md`;
  - `gradle/`, `gradlew*`, `settings.gradle.kts`, `http-client*.json*`.

  U-00a decides what replaces the build files.
- **The legacy CI** `.github/workflows/main.yml` is left unchanged (02-build.md); it belongs to no unit.
- **Deployment files, to step 4 (switch, packaging and deploy part):** `clevercloud/`, `.clever.json`, `.nvmrc`, `.github/dependabot.yml`, `.gitignore`, `gradle.properties`. Changing any of them needs `allowPaths` widened by the lead in step 4.
- **Left over:** none.

**Shared things, built early in U-00a:**
- the date serialisation `[y,m,d]`;
- the time zone (Europe/Amsterdam) and "today";
- the error-response helpers (400 with the message; 403 "Administrator rights required"; 401 "Token is not valid or has expired");
- UUID path parsing, in both the `toUUIDOrNull` and the `UUID.fromString` variants (D-1-11 context);
- soft-delete query helpers;
- the user lookup by email.

**Splits.** A unit that turns out too big is split by the lead, here, on the base branch, before work goes on. **2026-12-14: U-00 split into U-00a (skeleton and platform) and U-00b (parity harness); then U-00a split again into U-00a (platform) and U-00c (auth core and decoders), after the stack review of the U-00a brief. Then, 2026-12-15, U-00c split into U-00c (auth core) and U-00d (legacy decoders and the JVM oracle), after the stack review of the U-00c brief. Then, 2026-12-15, U-00d split into U-00d1 (scalar decoders, parameters) and U-00d2 (request bodies), after the stack review of the U-00d brief. Then, 2026-12-15, U-00d2 split into U-00d2a (receive gate, tokenizer, the office types) and U-00d2b (readers, the other 13 types), with the request types in `domain`, after the stack review of the U-00d2 brief. Then, 2026-12-16, U-00b split into U-00b1 (replay engine) and U-00b2 (test doubles), and U-00b1 split again into U-00b1a (scenario, labels, manifest) and U-00b1b (replay engine), after the stack review of the U-00b1 brief. Then, 2026-12-16, U-00b1b split into U-00b1b (client and comparison) and U-00b1c (replay loop and live proof), after the stack review of the U-00b1b brief. **Decisions of the lead, 2026-12-16:** every golden step has exactly one owner by the route rule: the unit that owns the route the step resolves to; steps that reach no route (a bad `%` in the path, HEAD, a wrong method, a non-GET on an unknown path) belong to U-00d1; empty path segments are skipped by routing, so a step with one resolves to its route and belongs to that route's owner (196-202, confirmed by the lead on 2026-12-16 after the U-00b1a review); U-00d1's row proves those steps through test routes, the owner is who makes the real app pass, `/health-check`, `/` and SPA paths to U-00a, and a `requires` field lists other units whose state a step needs. The signed masks of `parity.md` are applied by the engine from per-step manifest annotations and reported (`matched (mask X)`); steps 177-178 are an accepted difference, reported as such. All decided by the lead, Matheo Brise.**

**Estimates (for delivery to confirm, not commitments).** These are written here because the decide skill asks for them. `TEAM.md` says durations belong to the delivery lead; no delivery lead is named yet, so this is an exception, noted at gate 2. These are rough person-days for one engineer working with Claude.

| Unit | U-00a + U-00b1a + U-00b1b + U-00b1c + U-00b2 + U-00c + U-00d1 + U-00d2a + U-00d2b | U-01 | U-02 | U-03 | U-04 | U-05 | U-06 | U-07 | U-08 | U-09 | Total |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Days | 6-10 | 1-2 | 2-3 | 2-4 | 3-5 | 1-2 | 3-4 | 3-5 | 1-2 | 3-5 | 25-42 |

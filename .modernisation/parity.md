# Parity table

Tell the tests exactly what to compare and what to mask. Too strict wastes weeks. Too loose hides real gaps.
Nothing here counts until a human has signed it (see bottom).
Kept by the lead, checked by the proof hat. A change here, a new mask above all, is its own small pull request (`shared/mask-...`), signed by the client's decider and merged before the unit that needs it. It is never part of a unit's pull request.

**Status: SIGNED by the decider (Matheo Brise), 2026-12-14, as drafted.** Drafted by the lead (the same person, RK-1-08). No separate proof-hat review took place. In this solo run the lead also wears the proof hat, which breaks the rule that the proof hat is never the lead (RK-1-06). Gate 1 must say so.

| Interface type | Inventory IDs | Must be the same | Free to differ (mask) | Comparison method |
|---|---|---|---|---|
| Screens | S-01..S-12 | Routes, who can open each screen, visible fields, the labels and texts users read, the API calls each action makes (method, path, body) | Markup structure, CSS, component library, bundle | API-level parity first (the screens only call A-*). Plus one scripted browser walk-through per screen, compared for visible text and the calls made. Masks: none beyond the column on the left |
| Login and authorisation | I-01, A-03, all A-* | Who gets 200, 401 or 403 on every endpoint (normal, admin, anonymous, unverified email); first-login provisioning (name from email, enrolment); `/me` fields | Token format, JWKS caching, signature algorithm details | Golden cases with dev-realm users. Status code and body compared exactly |
| HTTP APIs | A-01..A-19 | Status code; JSON field names and values; date format (`[y,m,d]` arrays); text bodies of errors and of `/slack` replies; `Content-Type` main type; base64 body of `/reports` (D-1-05); **CORS response headers** (`Access-Control-*`, `Vary`) and the status of CORS preflights and refusals, as recorded in `golden/CORS` (added by the decider, 2026-12-14) | UUID values (compared by label, see masks); JSON key order; whitespace and indentation; header order; `charset` parameter | Replay `golden/A-*/inputs` in step order. Compare normalised JSON to `expected`. **List order is compared** unless a mask below says otherwise |
| Batches | B-01, B-03 | Which rows are created or changed (schedules, attendances, guest rows, `next_date`, `is_inactive`); which runs pick which rules | Run time within the cron minute; log lines; Quartz internals | DB state after one triggered run, compared by business keys (office, menu, date, user) |
| Reports (workbook) | F-01 (via A-18, E-01) | Sheet names and order; every non-empty cell value and its position | Workbook bytes, styles, fonts, column widths, POI metadata, zip order | Cell dump (`capture.py` `dump_xlsx`) compared exactly |
| Emails | E-01 | From, to, subject, plain-text body, attachment file name, attachment content (as F-01), attachment MIME type (D-1-06) | Message-ID, Date header, MIME boundaries, transfer encoding, the SMTP conversation | Local SMTP sink (mailpit), compared field by field. Confirmed by the decider on 2026-12-14 (gate 2): the parity harness sends through a local SMTP sink and compares the same fields as `golden/E-01`. An in-process `Mailer` fake is allowed for unit tests only |
| Slack messages | E-02, E-03, A-02 | Message text, attachment fields and buttons, button values, callback id, reply texts, which users get how many messages | Slack request ids, timestamps, HTTP client headers | Fake Slack endpoint (needs a configurable base URL in the new system, IMP-1-11) and the existing `SlackMessagesTest` cases. **Gap today**: outbound Slack is hard-coded to slack.com (`SlackApiClient.kt:55`). Gap accepted by the decider on 2026-12-14. Until a fake Slack exists, the reference is `SlackMessagesTest` and `LunchReminderServiceTest` |
| Database | I-05 | Business data as the API exposes it after each golden step: soft-delete flags, the tri-state `is_attending`, counts | Technical UUIDs (by label), physical order, the Flyway history table | **Compared through the API responses** of the golden scenario. A table dump is optional, not required. Amended by the decider on 2026-12-14 (gate 2), to match gate 1 (I-05 covered through the APIs) |

## Project-specific masks

| Interface ID | Field or pattern | Reason |
|---|---|---|
| all | Any UUID → a label (`{{office:Rotterdam}}`, `{{schedule:S1}}`, `{{UUID?}}`) | Random by design. The new system must return **the same entity**, not the same value |
| all | Any date → `D±n` relative to the capture day (Europe/Amsterdam) | Golden data is replayed on another day. Week numbers in sheet names are **not** masked: compare legacy and new on the same day, or re-capture |
| A-04, A-11, A-12, B-01 | Order of lists with **no** `ORDER BY` in the legacy: `GET /offices` (`OfficesService.kt:26-31`), `GET /recurrentschedules` (`RecurrentSchedulesService.kt:24-29`), `GET /recurrentSchedulesWithMenusInfo` (`RecurrentSchedulesWithMenuInfoService.kt:25,33`), and the dish UUIDs inside a menu (`MenusService.kt:41-45`, `MenusWithDishesNamesService.kt:28-37`) | PostgreSQL gives no order guarantee. Compare as sets. Signed 2026-12-14 |
| A-08, A-09, A-10, A-14, A-16, B-01 | Lists ordered **by date only** (`SchedulesService.kt:30` asc; `SchedulesWithMenuInfoService.kt:30,54`, `SchedulesWithAttendanceInfoService.kt:49`, `AttendancesWithScheduleInfoService.kt:51`, `ExternalAttendancesWithScheduleInfoService.kt:48` desc) | Compare in date order. Rows with the same date (S1 and S2 on D+1 in the scenario) are compared as a set. Signed 2026-12-14. Two captures gave the same order, but that is luck, not a guarantee |
| A-04 | Body of `POST /offices` on error (serialised exception object, D-1-11) | Contains JVM internals (class names, stack trace). Compare the status code and the presence of a body only. Signed 2026-12-14 |
| A-* error bodies | Exception message texts on 400 from Jackson or Ktor (`"Failed to convert request body..."`) | Framework wording. Compare the status code only. Signed 2026-12-14 |
| A-07, A-09, A-10, A-12, A-14, A-16, A-18 | Body of a 400 caused by a JVM parse failure: UUID (`Invalid UUID string: ...`, `A-07/expected/035`), date (`Text '...' could not be parsed at index 0`, `A-09/expected/049`), number (`For input string: ...`, `routes/Reports.kt:30-31`), month (`Invalid value for MonthOfYear ...`, `ReportService.kt:66`) | JVM wording that a Rust parser cannot produce naturally. Compare the status code (400) only. Signed by the decider, Matheo Brise, on 2026-12-14 (step 2, after the target stack review). The status code and the `Invalid UUID` text from `toUUIDOrNull` routes stay exact. Scope corrected by the decider on 2026-12-14 (gate 2): A-10 added; A-04, A-08 and A-11 removed, because their routes only use `toUUIDOrNull` |

## Accepted differences (not masks, not defect fixes)

| Where | Difference | Signed |
|---|---|---|
| B-04 Flyway at startup (`Application.kt:118`) | Retired. The Rust service only checks, read-only, that `flyway_schema_history` is at V12, and refuses to start otherwise | Matheo Brise, decider, 2026-12-14 (ADR-002 amendment 1) |
| JWT without `exp` | The legacy (java-jwt) accepts a signed token without `exp`; the Rust service rejects it with 401. Keycloak always sets `exp` | Matheo Brise, decider, 2026-12-14 (ADR-002 amendment 2) |
| JWT signature keys | The legacy (java-jwt) verifies ES512 and RSA keys of any size. The Rust service (jsonwebtoken on aws-lc) cannot verify ES512, and rejects RSA keys under 2048 bits: such tokens get 401. Operations to confirm the production realm key (Q-1-14) | Matheo Brise, decider, 2026-12-15 |
| Request input beyond what clients send | Not reproduced; such a request may get a different status or value than in the legacy: request charsets other than UTF-8, US-ASCII and ISO-8859-1 (with its aliases); UTF-16/32 auto-detection of the body; lone UTF-16 surrogate escapes; a duplicate key arriving after all fields were seen (a late `null` into a non-null field); request size limits (axum's defaults instead of Netty's 4096-byte request line and 8192-byte headers); raw request-target bytes that hyper rejects with a 400 before any application code (`"`, `<`, `>`, invalid UTF-8; Netty accepts them); non-ASCII parameter names, which match only ignoring ASCII case (Ktor's open-addressing case-insensitive map can also find `uuıd` or `uuİd` as `uuid`, depending on table layout: `golden/DECODE` 177-178). Everything else the JVM oracle and `golden/DECODE` record is reproduced | Matheo Brise, decider, 2026-12-15 (raw target bytes and non-ASCII names added the same day, from the U-00d1 review) |
| Users looked up by email (`UsersService.kt:34-35`) | The legacy caches users in memory for ever. The Rust service does not, so manual database fixes take effect immediately | Matheo Brise, decider, 2026-12-14 (ADR-002 amendment 1) |

## How to run the parity suite

- **Capture (legacy):** `.modernisation/golden/capture/run-legacy.sh` (local isolated stack on ports 55432, 58081, 51025/58025 and 18080; never production).
- **Verify command:** `DATABASE_URL=<postgres with CREATEDB> chef-rs/verify.sh`. It runs fmt, clippy (`-D warnings`), every workspace test (the parity replay joins with U-00b), the crypto-provider check and the build of the binary without dev-dependencies. CI runs exactly this (`.github/workflows/chef-rs.yml`). Recorded by the lead on 2026-12-14 (U-00a).
- **One unit only:** (step 3)
- **Where the report goes:** (step 3)
- **Safe to run by several people at once:** the verify command, yes: port 0 and one database per test. Use one Postgres per session, because sqlx's test cleanup may drop other runs' test databases. The legacy capture (`run-legacy.sh`), no: it uses fixed local ports, so run it on separate machines.

## Sign-off

- Signed by: Matheo Brise, decider (stated in chat; also the lead and the proof hat, see RK-1-06 and RK-1-08)
- Date: 2026-12-14
- Amended 2026-12-14 by the decider: a seventh mask row (JVM parse-error bodies), on branch `shared/mask-jvm-parse-texts`; its scope was corrected at gate 2 (`shared/parity-gate2`). Also at gate 2: the Database row was aligned with gate 1, the Emails method was confirmed, and the "Accepted differences" table (user cache, B-04) was signed with ADR-002 amendment 1.
- Amended 2026-12-14 by the decider (`shared/parity-cors-jwt`): CORS headers must be the same; JWT `exp` required is an accepted difference.
- Amended 2026-12-15 by the decider (`shared/parity-jwt-keys`): JWT signature keys (ES512, RSA under 2048 bits) are an accepted difference.
- Amended 2026-12-15 by the decider (`shared/parity-input-boundary`): input classes beyond what clients send are an accepted difference.
- Scope: the whole table, the six project-specific mask rows (presented in chat as five: the two error-body masks were described together), and the outbound Slack gap (Slack messages row) with its replacement reference

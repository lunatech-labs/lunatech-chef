# Improvement backlog (for later, not in this migration)

Everything noticed that is worth doing after go-live, so scope stays honest and nothing is lost. Fed all through the project, handed over with the handover pack. Bugs kept on purpose live in `known-defects.md`; they are the first items of this backlog and are not copied here.

| ID | Item | Type | Why it matters | Source | Found in step | Suggested priority |
|---|---|---|---|---|---|---|
| IB-01 | N+1 queries in every `*WithInfo` service and in menus listing | performance | One query per row; grows with data | M-05, M-06, M-08, M-09 scans | 1 | medium |
| IB-02 | No indexes on `schedules.date`, `schedules.office_uuid`, `attendances.schedule_uuid`, `attendances.user_uuid`, `external_attendances.schedule_uuid` | performance | Full scans on every listing | db/migration V5-V9 | 1 | medium |
| IB-03 | No unique constraints: (schedule, user) on attendances, schedule on external_attendances, (menu, dish) on dishes_on_menus | data quality | Duplicates possible | db/migration V4, V8, V9 | 1 | medium |
| IB-04 | No CHECK on `attendances_count` (SMALLINT, negatives allowed) and `repetition_days` (0 or negative allowed) | data quality | Bad values accepted | db/migration V6, V9 | 1 | low |
| IB-05 | No audit columns (created/updated at/by) | operations | Changes cannot be traced | db/migration V1-V12 | 1 | low |
| IB-06 | Mapper sentinels (all-zero UUID, "", `LocalDate.now()`) hide join misses | debt | Silent wrong data | API/persistence/schemas/Utils.kt:5-8 | 1 | medium |
| IB-07 | Timezones implicit: B-01, B-02 and data services use JVM zone, Slack uses Europe/Amsterdam | operations | Behaviour depends on server zone and DST | RSJob.kt:29, MRJob.kt:38, LunchReminderService.kt:29 | 1 | medium |
| IB-08 | Quartz scheduler never shut down; RAMJobStore, no misfire policy | operations | No catch-up, unclean stop | Application.kt:145,217-220 | 1 | low |
| IB-09 | Slack client: no timeouts, retries, 429 handling; legacy attachments instead of Block Kit; token env var named `SLACK_USER_TOKEN` | operations | Fragile integration | slackbot/SlackApiClient.kt:92-101 | 1 | medium |
| IB-10 | Mail: no retry or alert on failure; env var `SENDGRID_PORT` left over; `mailer.user` = `mailer.password` = API key; config may fail to load if unset even with reports disabled (to verify) | operations | Missed finance report goes unnoticed | MRJob.kt:62-71; application.conf:39-46 | 1 | medium |
| IB-11 | CORS allows any host | security | Wider attack surface than needed | Application.kt:170-180 | 1 | medium |
| IB-12 | Role checks for screens only in the SPA, while all lists are fetched for every user at bootstrap | security | Non-admins download admin data | FE/redux/users/UsersActionCreators.js:54-69 | 1 | low |
| IB-13 | Frontend structure: components defined inside `Main`, edit screens rely on router state, navigation before API result, no delete confirmation | debt | Remounts, lost state, silent errors | FE/components/Main.jsx:196-400 | 1 | medium |
| IB-14 | Dead code: `UUIDSerializer`, `SchedulesService.getAfterDate`, `AttendancesService.insertAttendanceForUser`, `serviceWorker.js`, unused npm deps (redux-logger, redux-thunk), no-op `KotlinModule.Builder()` | debt | Noise | serialization/UUIDSerializer.kt; Application.kt:98; package.json | 1 | low |
| IB-15 | Inconsistent API naming (`/recurrentschedules` vs `/recurrentSchedulesWithMenusInfo`, query `office` holds a UUID); uniform error handling (catch-all 400 with raw message) | debt | Harder to use the API | API/routes/* | 1 | low |
| IB-16 | Documentation drift: CLAUDE.md says React 18 and `App.js`; code is React 19 and `App.jsx`; comment says admin role from ID token | debt | Misleads contributors | CLAUDE.md; FE/package.json; API/auth/AdminAuthorization.kt:17 | 1 | low |
| IB-17 | Dietary restriction columns dropped from users in V12 (data lost); opt-out only used by Slack | improvement | Possible missing feature | db/migration V12 | 1 | low |
| IB-18 | Check real callers of S-23, A-01, A-06, A-08, A-11, A-14, A-15, A-18 (access logs) and remove the unused ones | debt | Smaller surface; kept in the migration for now | Q-1 answer, Leonor, 2026-11-27 | 1 | low |
| IB-19 | Review the monthly report with finance (NL): week numbering independent of server locale (D-09), external guests summed per week (D-08), D-10 edge cases | data quality | Finance figures may be wrong today | Q-2 answer, Leonor, 2026-11-27 | 1 | medium |
| IB-20 | Review marking users inactive from Slack membership (R-012, D-11 pagination; D-29: run the activity sync before reading the open lunches, and even when none are open) | improvement | Wrong inactive flags hide people | Q-3 answer, Leonor, 2026-11-27 | 1 | low |
| IB-21 | Real health check that checks the database (D-24); find out who calls `/health-check` | operations | "Nice to have" per answer; outages go unnoticed | Q-5 answer, Leonor, 2026-11-27 | 1 | low |
| IB-22 | Make the production runtime explicit: cron overrides, JVM timezone and locale, instance count, override.conf | operations | Behaviour depends on unseen config | Q-6 answer, Leonor, 2026-11-27 | 1 | medium |
| IB-23 | Deleted users: stop logins on a deleted account, allow the email to be reused, match emails case-insensitively (R-005, D-01) | security | Former employees keep access | Questionnaire answer, Tanguy Serrand, 2026-12-01 (Q10) | 1 | high |
| IB-24 | Only admins may change the external-guest count through the API (R-008, D-04) | security | Any user can change any lunch's count | Questionnaire answer, Tanguy Serrand, 2026-12-01 (Q12) | 1 | medium |
| IB-25 | Deleting an office or menu should also stop its recurring lunches; decide about today's lunch (R-020, R-021, D-06) | data quality | Ghost lunches and reminders | Questionnaire answer, Tanguy Serrand, 2026-12-01 (Q15) | 1 | medium |
| IB-26 | Deleting a dish should not change past menus (R-022) | data quality | History rewritten | Questionnaire answer, Tanguy Serrand, 2026-12-01 (Q16) | 1 | low |
| IB-27 | Recurring rules whose next date is today or past should catch up instead of stopping forever (R-042, D-05) | improvement | Lunches silently stop appearing | Questionnaire answer, Tanguy Serrand, 2026-12-01 (Q21) | 1 | high |
| IB-28 | Recurring generation: skip weekends, public holidays and days that already have a lunch (R-043) | improvement | Unwanted lunches | Questionnaire answer, Tanguy Serrand, 2026-12-01 (Q22) | 1 | low |
| IB-29 | Return a clean error message without a stack trace on POST `/offices` with a bad body (D-21; today the serialised Jackson exception, 76 KB, JVM frames and versions) | security | Leaks internals; huge error body | Step 2 decision, Tanguy Serrand, 2026-12-03 | 2 | medium |
| IB-30 | Modernise the frontend (look and code) once the Rust backend is live: same functionality and exact texts (`parity.md` screens rule) | improvement | Kept unchanged in this migration (ADR-002) | Gate 2 finding m-5, 2026-12-04 | 2 | low |


Type values: `improvement` (new or better behaviour), `debt` (code, tests, structure), `performance`, `security`, `operations`, `data quality`, `client request` (asked during the project, sent here by the PO).

Source: who raised it (module, user, reviewer finding, gate review). Priority is a suggestion: the client's decision owner and the PO order this list.

Rules: nothing here is built during the migration. An item moves out only through a signed scope decision.

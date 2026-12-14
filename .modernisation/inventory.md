# Functional inventory

**The inventory is the scope.** Everything not in it will not be rebuilt. Everything in it will be tested.

Kept by the lead. Drafted from the code at the split of step 1 (2026-12-14, baseline `aa5c15a`), to be confirmed with the business. Someone who finds a missing item while reading their lane raises a question for the lead instead of adding a row.

**Confirmation, 2026-12-14:** all 45 items confirmed live and in scope by Matheo Brise (business expert). Nothing is dead or out of scope, including `POST /attendances`, `/loginUser` and the raw CRUD GETs. For B-01..B-03, "in scope" does not tell whether the job is switched on in production (Q-1-05).

Status: `CONFIRMED` (a human confirmed it with users), `UNCONFIRMED` (found in code, not yet confirmed), `DEAD` (confirmed unused, out of scope), `OUT` (confirmed out of scope for another reason).

Paths: `api/` = `src/main/com/lunatech/chef/api/`, `fe/` = `frontend/src/`, `mig/` = `src/main/resources/db/migration/`.

## Census (2026-12-14, baseline `aa5c15a`)

| Part | Files | Lines | Notes |
|---|---|---|---|
| Backend Kotlin (`src/main`) | 80 | 4,560 | Kotlin 2.4.20, JVM toolchain 25, Ktor plugin 3.6.2 (`build.gradle.kts:4-21`; CLAUDE.md says Ktor 3.3), Netty `EngineMain` |
| of which `persistence/` | 29 | 1,898 | Ktorm schemas (9 tables) + 17 services |
| of which `routes/` | 19 | 1,197 | 47 HTTP endpoints |
| of which `domain/`, `config/`, `auth/`, `schedulers/`, `slackbot/`, `serialization/`, `Application.kt` | 32 | 1,465 | |
| Backend tests (`src/test/kotlin`) | 49 | 9,826 | Testcontainers (Postgres + Keycloak); route, service, Slack and scheduler tests |
| Frontend (`frontend/src`) | 51 | 4,929 | React 19.3, react-router 7, react-oidc-context 3, Redux Toolkit, Vite 8 (`frontend/package.json:22-57`; CLAUDE.md says React 18) |
| SQL migrations (Flyway) | 12 | 115 | V1-V12, 9 tables |
| Config | 4 | | `application.conf`, `quartz.properties`, `logback.xml`, `override.conf` (git-ignored, local secrets, not read) |
| HTTP samples | 15 | | `requests/*.http` |

- **Build:** Gradle Kotlin DSL; `buildAll` = `assemble` + `npm ci` + `npm run build` in `frontend/` (`build.gradle.kts:89-119`). Clever Cloud builds `buildAll installDist` (`clevercloud/gradle.json:2-5`), runs the installDist script via `CC_RUN_COMMAND` (CLAUDE.md, not verifiable from the repo).
- **Entry points:** `Application.kt` module (routes, auth, CORS, StatusPages, Quartz start `Application.kt:213-216`, Flyway `Application.kt:118`); SPA served from `frontend/build` (`Application.kt:225-257`).
- **Database:** PostgreSQL, Hikari pool 5 (`application.conf:15-21`), Flyway default config (`persistence/DBEvolution.kt:8-9`).
- **Schedulers:** Quartz RAMJobStore, 3 threads (`quartz.properties:2-7`), three jobs, all disabled by default (`application.conf:48-72`).
- **External calls:** Keycloak JWKS, Slack Web API, SMTP (Mailpace). No queues, no file drops.

## 1. Screens and pages

All in `fe/components/Main.jsx:408-456` (router). Admin screens are wrapped in `ProtectedRoutes` (`fe/components/auth/ProtectedRoutes.jsx:5`), which only hides them; the server enforces roles.

| ID | Name | What users do | Source | Status | Confirmed by |
|---|---|---|---|---|---|
| S-01 | Login | Sign in through Keycloak (OIDC redirect) | `fe/components/auth/Login.jsx:6`, `Main.jsx:455` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| S-02 | `/redirect` | OIDC callback | `fe/components/auth/Redirect.jsx:7`, `Main.jsx:456` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| S-03 | `/` Lunches I'm attending | See upcoming lunches, tick or untick attendance, filter by office | `fe/components/ListMealsForUser.jsx:13`, `Main.jsx:410` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| S-04 | `/whoisjoining` Who is joining | See attendees per lunch, filter by date and office; admins edit guest counts | `fe/components/WhoIsJoining.jsx:15`, `Main.jsx:411-414` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| S-05 | `/userProfile` Profile | Choose preferred office, opt out of all lunches | `fe/components/UserProfile.jsx:9`, `Main.jsx:438` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| S-06 | `/alloffices`, `/newoffice`, `/editoffice` | Admin: list, add, edit, delete offices | `fe/components/admin/offices/`, `Main.jsx:415-418` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| S-07 | `/alldishes`, `/newdish`, `/editdish` | Admin: list, add, edit, delete dishes (name, description ≤200, 8 dietary flags) | `fe/components/admin/dishes/`, `Main.jsx:420-422` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| S-08 | `/allmenus`, `/newmenu`, `/editmenu` | Admin: list, add, edit, delete menus (name + dishes) | `fe/components/admin/menus/`, `Main.jsx:424-426` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| S-09 | `/allschedules`, `/newschedule`, `/editschedule` | Admin: plan lunches (menu, office, date, repeat every 0/7/14/21/28 days), edit, delete | `fe/components/admin/schedules/`, `AddSchedule.jsx:103-119`, `Main.jsx:428-430` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| S-10 | `/allusers`, `/edituser` | Admin: list users (show inactive toggle), edit office and opt-out, delete | `fe/components/admin/users/`, `Main.jsx:431-432` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| S-11 | `/monthlyreports` | Admin: pick year and month, download the xlsx report | `fe/components/admin/reports/MonthlyReports.jsx:8`, `Main.jsx:434` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| S-12 | `/loginUser`, `*` | Login component when signed in; anything else redirects to `/` | `Main.jsx:437-442` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |

## 2. APIs

Auth: `none`; `user` = valid Keycloak token (`Application.kt:231`); `admin-W` = GET for any user, writes admin only (`Application.kt:243-249`, `auth/AdminAuthorization.kt:44-48`); `admin` (`Application.kt:250-252`); `own/admin` = the user's own data or admin.

| ID | Name | Who calls it, with what | Source | Status | Confirmed by |
|---|---|---|---|---|---|
| A-01 | `GET /health-check` | Uptime check (caller UNCONFIRMED), no auth, no DB check | `api/routes/HealthCheck.kt:9` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| A-02 | `POST /slack` | Slack interactive buttons (reminder replies); HMAC signature, no token | `api/routes/SlackInteraction.kt:118` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| A-03 | `GET /me` | Frontend at login; provisions first-time users and enrols them in upcoming lunches | `api/routes/Me.kt:47` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| A-04 | `/offices` CRUD (5 endpoints) | Admin screens S-06; `admin-W` | `api/routes/Offices.kt:33-73` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| A-05 | `/dishes` CRUD (5) | Admin screens S-07; `admin-W` | `api/routes/Dishes.kt:41-81` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| A-06 | `/menus` CRUD (5) | Admin screens S-08; `admin-W` | `api/routes/Menus.kt:34-80` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| A-07 | `GET /menusWithDishesInfo[/{uuid}]` (2) | Menu list S-08; `user` | `api/routes/MenusWithDishesInfo.kt:18-25` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| A-08 | `/schedules` CRUD (5) | S-09; POST also creates attendances for all users and a guest row; `admin-W` | `api/routes/Schedules.kt:44-106` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| A-09 | `GET /schedulesWithMenusInfo[/{uuid}]` (2) | S-09; `fromdate`, `office` filters; `user` | `api/routes/SchedulesWithMenusInfo.kt:22-36` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| A-10 | `GET /schedulesWithAttendanceInfo` | S-04; `fromdate`, `office`; `user` | `api/routes/SchedulesWithAttendanceInfo.kt:19` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| A-11 | `/recurrentschedules` CRUD (5) | S-09; `admin-W` | `api/routes/RecurrentSchedules.kt:37-76` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| A-12 | `GET /recurrentSchedulesWithMenusInfo[/{uuid}]` (2) | S-09; `office`; `user` | `api/routes/RecurrentSchedulesWithMenusInfo.kt:20-31` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| A-13 | `POST /attendances`, `PUT /attendances/{uuid}` | S-03 (PUT `{isAttending}`); `own/admin` | `api/routes/Attendances.kt:32-49` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| A-14 | `GET /attendancesWithScheduleInfo/{useruuid}` | S-03; `fromdate`, `office`; `user`, no ownership check | `api/routes/AttendancesWithScheduleInfo.kt:22` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| A-15 | `PUT /externalAttendances/{uuid}` | S-04 guest count; `user`, no admin check | `api/routes/ExternalAttendances.kt:26` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| A-16 | `GET /externalAttendancesWithScheduleInfo` | S-04; `fromdate`, `office`; `user` | `api/routes/ExternalAttendancesWithScheduleInfo.kt:19` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| A-17 | `/users` (GET list, POST, GET/PUT/DELETE by uuid) | S-05, S-10; list/create/delete admin, read/update `own/admin` | `api/routes/Users.kt:37-86` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| A-18 | `GET /reports?year&month` | S-11; returns the xlsx **base64-encoded** with xlsx content type; `admin` | `api/routes/Reports.kt:28-47` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| A-19 | `GET /` and SPA fallback | Browser; serves `frontend/build` | `Application.kt:225-257` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |

## 3. Schedulers and batches

| ID | Name | When it runs | What it changes | Source | Status | Confirmed by |
|---|---|---|---|---|---|---|
| B-01 | Recurrent schedules (RSJob) | `0 0 1 ? * MON` (JVM zone), env `RECURRENT_SCHEDULES_CRON`; off unless `RECURRENT_SCHEDULES_ENABLED` | For each recurrent rule with `next_date` in (today, today+7]: inserts schedule, an attendance (unanswered) for every non-deleted user, a guest-count row; advances `next_date` by `repetition_days` | `api/schedulers/recurrentschedules/RSJob.kt:27-69`, `RCSchedulerTrigger.kt:14-38`, `application.conf:60-65` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| B-02 | Monthly report (MRJob) | `0 0 2 1 * ?` (JVM zone), env `MONTHLY_REPORTS_CRON`; off unless `MONTHLY_REPORTS_ENABLED` | Builds last month's workbook (F-01), emails it (E-01). No DB writes | `api/schedulers/monthlyreports/MRJob.kt:28-73`, `MRSchedulerTrigger.kt:14-40`, `application.conf:67-72` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| B-03 | Slack lunch reminders (SBJob) | `0 0 10 ? * MON,TUE` Europe/Amsterdam, env `SLACKBOT_CRON`; off unless `SLACKBOT_ENABLED` | DMs users with unanswered attendances for today..today+4; syncs `users.is_inactive` from Slack membership | `api/schedulers/slackbot/SBJob.kt:16-22`, `SBSchedulerTrigger.kt:12-30`, `api/slackbot/LunchReminderService.kt:25-99`, `application.conf:48-58` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| B-04 | Flyway migrations | Every startup | Schema V1-V12 | `api/persistence/DBEvolution.kt:8-9`, `Application.kt:118` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |

## 4. Files in and out

| ID | Name | Format | Partner | Timing | Source | Status | Confirmed by |
|---|---|---|---|---|---|---|---|
| F-01 | Monthly attendance workbook | xlsx (Apache POI), in memory: one sheet per week ("Week N", locale-dependent week number) or "No attendants"; per (city, date) three columns: internal attendees, external attendees, total; names below | Finance (via E-01); admins (via A-18) | Monthly (B-02) and on demand (A-18) | `api/persistence/services/ExcelService.kt:25-163`, `ReportService.kt:36-71` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |

No file drops or imports found.

## 5. Integrations

| ID | Name | Queue or external system | Direction | Source | Status | Confirmed by |
|---|---|---|---|---|---|---|
| I-01 | Keycloak | `keycloak.lunatech.com`, realm `lunatech`, client `lunachef`: OIDC login (frontend), JWKS signature + issuer + audience check, `email_verified`, flat `roles` claim with `admin` | in | `api/auth/KeycloakAuth.kt:37-74`, `Application.kt:109-113,207-209`, `application.conf:23-30`, `fe/index.jsx:17-21` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| I-02 | Slack Web API | `users.list`, `conversations.open`, `chat.postMessage`; token `SLACK_USER_TOKEN` | out | `api/slackbot/SlackApiClient.kt:59-101`, `SlackMessages.kt:13-64` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| I-03 | Slack interactivity | Button callbacks to A-02, signing secret `SLACK_SIGNING_SECRET` | in | `api/routes/SlackInteraction.kt:66-170` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| I-04 | SMTP (Mailpace) | `smtp.mailpace.com:587`, user = password = `MAILPACE_API_KEY` | out | `application.conf:39-46`, `MRJob.kt:62-71` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| I-05 | PostgreSQL | Clever Cloud add-on (`POSTGRESQL_ADDON_*`), 9 tables (see data dictionary in module summaries) | in/out | `application.conf:15-21`, `mig/V1`-`V12` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |

## 6. Emails and reports

| ID | Name | Who receives it | Trigger | Source | Status | Confirmed by |
|---|---|---|---|---|---|---|
| E-01 | Monthly report email | `finance@lunatech.nl` by default, env `EMAIL_RECIPIENTS`; from `chef@lunatech.nl`; subject "Lunatech chef monthly report"; body names the month (upper case); attachment `report.xlsx` | B-02 | `application.conf:32-37`, `MRJob.kt:49-60` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| E-02 | Slack lunch reminder DM | Each user with an unanswered attendance in the next 5 days | B-03 | `api/slackbot/SlackMessages.kt:13-53` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| E-03 | Slack reply texts | The user who clicked | A-02 | `api/slackbot/SlackMessages.kt:55-64` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |
| E-04 | On-demand report download | Admins | S-11 / A-18 | `fe/redux/reports/ReportsActionCreators.js:5-39` | CONFIRMED | Matheo Brise (business expert), 2026-12-14 |

## Manual workarounds and tribal knowledge
(Things users do around the system that the code does not show.) Told by Matheo Brise (business expert), 2026-12-14:

- **Users are fixed directly in the database**, for example to undelete a returning colleague (D-1-17).
- **Recurring lunches are re-created by hand** when they stop or are wrong (D-1-09, D-1-19).
- **Monthly report figures are corrected by hand** (D-1-07, D-1-20).

How often, by whom and with what SQL or tool is not known yet. These are inputs for the switch runbook (step 4) and the improvement backlog.

## What "correct" looks like
(Per interface, as told by users. Link to golden datasets.)

- **F-01, E-01, A-18 (monthly report):** finance depends on it and relies on the **exact layout**: sheet names `Week N`, the cell texts and their positions. Parity compares cell by cell (`golden/A-18`, `golden/E-01`). Matheo Brise (business expert), 2026-12-14.
- Other interfaces: the golden datasets in `golden/` are the reference until the business says otherwise.

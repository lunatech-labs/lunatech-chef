# Functional inventory

**The inventory is the scope.** Everything not in it will not be rebuilt. Everything in it will be tested.

Status: `CONFIRMED` (a human confirmed it with users), `UNCONFIRMED` (found in code, not yet confirmed), `DEAD` (confirmed unused, out of scope), `OUT` (confirmed out of scope for another reason).

Paths: `API/` = `src/main/com/lunatech/chef/api/`, `FE/` = `frontend/src/`, `RES/` = `src/main/resources/`.

## 0. Census (2026-11-26, baseline `098abd8`)

| Item | Value |
|---|---|
| Production code | 147 files, 8,699 lines (cloc): Kotlin 3,937 (80 files), JSX 3,299 (29), JS 1,208 (22), CSS 126, SQL 114 (12 migrations) |
| Tests | Kotlin 8,049 lines (49 files, JUnit 6 + Testcontainers Postgres/Keycloak); frontend 3 test files (vitest) |
| Build | Gradle Kotlin DSL (`build.gradle.kts`), JDK 25 toolchain (`:20`), Ktor plugin 3.6, node-gradle builds the SPA (`buildFrontApp`), ktlint, docker-compose plugin for `devRun` |
| Backend | Ktor 3 on Netty (`EngineMain`, `build.gradle.kts:16`), Jackson, Ktorm 4.2, HikariCP, Flyway 13, Quartz 2.5 (RAMJobStore), Apache POI 6 (xlsx), simple-java-mail 9, Ktor client Apache5 (Slack) |
| Frontend | React 19 (CLAUDE.md says 18: doc drift), Vite 8, react-router 7, Redux Toolkit, react-final-form, react-bootstrap, axios, oidc-client-ts |
| Entry points | `API/Application.kt` (module, all routes `:223-258`), SPA served by `singlePageApplication` (`:255`), three Quartz jobs (`:145-168`) |
| Database | PostgreSQL, 9 tables (offices, dishes, menus, dishes_on_menus, schedules, recurrent_schedules, users, attendances, external_attendances), Flyway V1-V12 run at boot (`Application.kt:118`) |
| Config | `RES/application.conf` + git-ignored `override.conf` (`:74`); env vars on Clever Cloud |
| External systems | Keycloak (OIDC/JWKS), Slack Web API (out) and Slack interactivity (in), SMTP relay Mailpace (out) |
| Hosting | Clever Cloud, single XS instance, `installDist` start script |

## 1. Screens and pages
| ID | Name | What users do | Source | Status | Confirmed by |
|---|---|---|---|---|---|
| S-01 | Login / landing | Click "Sign in", Keycloak redirect. Shown whenever there is no session | FE/components/auth/Login.jsx:6-32, Main.jsx:452-458 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-02 | OIDC redirect landing | Return from Keycloak on `/redirect` | FE/components/auth/Redirect.jsx:7-22, Main.jsx:456 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-03 | Signing-in placeholder | Wait while OIDC loads and `GET /me` provisions the user | FE/components/Main.jsx:446-451 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-04 | My lunches (`/`) | See upcoming meals, tick/untick attendance (saves immediately), filter by office | FE/components/ListMealsForUser.jsx:13-186 | CONFIRMED (Q-4: users answer in the web app; S-04 loads A-12, saves via A-19, FE/redux/attendance/AttendanceActionCreators.js:19,35) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |
| S-05 | Who's joining? (`/whoisjoining`) | Filter by office and date, see attendee counts and names; admin edits external (guest) count | FE/components/WhoIsJoining.jsx:15-249 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-06 | User profile (`/userProfile`) | Set preferred office, opt out of all lunches | FE/components/UserProfile.jsx:9-82 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-07 | Offices list (`/alloffices`, admin) | List, edit, delete offices | FE/components/admin/offices/ListOffice.jsx | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-08 | New office (`/newoffice`, admin) | Create office (city, country) | FE/components/admin/offices/AddOffice.jsx:10-40 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-09 | Edit office (`/editoffice`, admin) | Edit city, country | FE/components/admin/offices/EditOffice.jsx:9-63 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-10 | Dishes list (`/alldishes`, admin) | List with dietary flags, edit, delete | FE/components/admin/dishes/ListDishes.jsx | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-11 | New dish (`/newdish`, admin) | Name (max 60), description (max 200), 8 dietary flags | FE/components/admin/dishes/AddDish.jsx:10-53 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-12 | Edit dish (`/editdish`, admin) | Same fields | FE/components/admin/dishes/EditDish.jsx:10-52 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-13 | Menus list (`/allmenus`, admin) | List, edit, delete menus | FE/components/admin/menus/ListMenus.jsx | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-14 | New menu (`/newmenu`, admin) | Name + dish checkboxes | FE/components/admin/menus/AddMenu.jsx:10-45 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-15 | Edit menu (`/editmenu`, admin) | Same | FE/components/admin/menus/EditMenu.jsx:11-21 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-16 | Scheduled lunches (`/allschedules`, admin) | Filter by office/date; edit/delete single and recurrent schedules | FE/components/admin/schedules/ListSchedules.jsx:17-260 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-17 | New schedule (`/newschedule`, admin) | Menu, office, date, repetition (single or every 7/14/21/28 days) | FE/components/admin/schedules/AddSchedule.jsx:9-151 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-18 | Edit schedule (`/editschedule`, admin) | Edit single (menu, office, date) or recurrent (menu, office, repetition) | FE/components/admin/schedules/EditSchedule.jsx:9-187 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-19 | Employees (`/allusers`, admin) | List sorted by name, "Show inactive" toggle, edit, delete | FE/components/admin/users/ListUsers.jsx:11-128 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-20 | Edit employee (`/edituser`, admin) | Set office and opt-out for a user | FE/components/admin/users/EditUser.jsx:8-103 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-21 | Monthly reports (`/monthlyreports`, admin) | Pick year (2023..now) and month, download xlsx | FE/components/admin/reports/MonthlyReports.jsx:8-97 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-22 | Sidebar / navigation shell | Navigate, log out; admin items only for admins; unknown paths redirect to `/` | FE/components/shared/Sidebar.jsx:18-117, Main.jsx:439-442 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| S-23 | `/loginUser` | Renders Login for an already authenticated user; nothing links to it | FE/components/Main.jsx:437 | CONFIRMED (in scope, keep as legacy; caller unknown, IB-18/IB-21) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |

## 2. APIs
Auth: `none`, `user` (valid Keycloak token), `admin` (`roles` claim contains `admin`), `owner` (own record or admin). All routes `API/Application.kt:223-258`.

| ID | Name | Who calls it, with what | Source | Status | Confirmed by |
|---|---|---|---|---|---|
| A-01 | GET `/` | Browser; serves `frontend/build/index.html` (none) | API/Application.kt:225 | CONFIRMED (in scope, keep as legacy; caller unknown, IB-18/IB-21) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |
| A-02 | GET `/health-check` | Caller unknown (Q-5); 200, checks nothing (none) | API/routes/HealthCheck.kt:9 | CONFIRMED (in scope, keep as legacy; caller unknown, IB-18/IB-21) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |
| A-03 | POST `/slack` | Slack interactivity; HMAC signature, updates attendance (none/HMAC) | API/routes/SlackInteraction.kt:111-172 | CONFIRMED (users answer by clicking the Slack message) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |
| A-04 | GET `/me` | SPA at login; returns profile, provisions first-time user (user) | API/routes/Me.kt:46-55 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| A-05 | GET `/menusWithDishesInfo` | SPA bootstrap (user) | API/routes/MenusWithDishesInfo.kt:18 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| A-06 | GET `/menusWithDishesInfo/{uuid}` | No frontend caller found (user) | API/routes/MenusWithDishesInfo.kt:25 | CONFIRMED (in scope, keep as legacy; caller unknown, IB-18/IB-21) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |
| A-07 | GET `/schedulesWithMenusInfo?fromdate&office` | SPA bootstrap, S-16 (user) | API/routes/SchedulesWithMenusInfo.kt:22 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| A-08 | GET `/schedulesWithMenusInfo/{uuid}` | No frontend caller found (user) | API/routes/SchedulesWithMenusInfo.kt:36 | CONFIRMED (in scope, keep as legacy; caller unknown, IB-18/IB-21) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |
| A-09 | GET `/schedulesWithAttendanceInfo?fromdate&office` | S-05 (user); returns attendee User objects | API/routes/SchedulesWithAttendanceInfo.kt:19 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| A-10 | GET `/recurrentSchedulesWithMenusInfo?office` | SPA bootstrap, S-16 (user) | API/routes/RecurrentSchedulesWithMenusInfo.kt:20 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| A-11 | GET `/recurrentSchedulesWithMenusInfo/{uuid}` | No frontend caller found (user) | API/routes/RecurrentSchedulesWithMenusInfo.kt:31 | CONFIRMED (in scope, keep as legacy; caller unknown, IB-18/IB-21) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |
| A-12 | GET `/attendancesWithScheduleInfo/{useruuid}?fromdate&office` | S-04 (user, no ownership check) | API/routes/AttendancesWithScheduleInfo.kt:22 | CONFIRMED (Q-4: users answer in the web app; S-04 loads A-12, saves via A-19, FE/redux/attendance/AttendanceActionCreators.js:19,35) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |
| A-13 | GET `/users` | S-19 (admin) | API/routes/Users.kt:37-40 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| A-14 | POST `/users` | No frontend caller found (admin) | API/routes/Users.kt:43-52 | CONFIRMED (in scope, keep as legacy; caller unknown, IB-18/IB-21) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |
| A-15 | GET `/users/{uuid}` | No frontend caller found (owner) | API/routes/Users.kt:57-66 | CONFIRMED (in scope, keep as legacy; caller unknown, IB-18/IB-21) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |
| A-16 | PUT `/users/{uuid}` | S-06, S-20 (owner) | API/routes/Users.kt:69-83 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| A-17 | DELETE `/users/{uuid}` | S-19 (admin); soft delete + all attendances | API/routes/Users.kt:86-92 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| A-18 | POST `/attendances` | No frontend caller found (owner) | API/routes/Attendances.kt:32-41 | CONFIRMED (in scope, keep as legacy; caller unknown, IB-18/IB-21) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |
| A-19 | PUT `/attendances/{uuid}` | S-04 (owner) | API/routes/Attendances.kt:45-56 | CONFIRMED (Q-4: users answer in the web app; S-04 loads A-12, saves via A-19, FE/redux/attendance/AttendanceActionCreators.js:19,35) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |
| A-20 | PUT `/externalAttendances/{uuid}` | S-05 admin block (any user server-side) | API/routes/ExternalAttendances.kt:26-39 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| A-21 | GET `/externalAttendancesWithScheduleInfo?fromdate&office` | S-05 (user) | API/routes/ExternalAttendancesWithScheduleInfo.kt:19 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| A-22..A-26 | Offices CRUD: GET/POST `/offices`, GET/PUT/DELETE `/offices/{uuid}` | S-07..S-09, bootstrap (GET user, writes admin) | API/routes/Offices.kt:33-73 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| A-27..A-31 | Dishes CRUD: GET/POST `/dishes`, GET/PUT/DELETE `/dishes/{uuid}` | S-10..S-12, bootstrap | API/routes/Dishes.kt:41-81 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| A-32..A-36 | Menus CRUD: GET/POST `/menus`, GET/PUT/DELETE `/menus/{uuid}` | S-13..S-15 | API/routes/Menus.kt:34-80 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| A-37..A-41 | Schedules CRUD: GET/POST `/schedules`, GET/PUT/DELETE `/schedules/{uuid}`; POST also creates attendances for all users and one external-attendance row | S-16..S-18 | API/routes/Schedules.kt:44-114 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| A-42..A-46 | Recurrent schedules CRUD: GET/POST `/recurrentschedules`, GET/PUT/DELETE `/recurrentschedules/{uuid}` | S-16..S-18 | API/routes/RecurrentSchedules.kt:37-76 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| A-47 | GET `/reports?year&month` | S-21 (admin); Base64-encoded xlsx body | API/routes/Reports.kt:28-53 | CONFIRMED (consumer: finance, NL only; keep as legacy) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |

Individual endpoints inside the grouped CRUD rows keep their own IDs (A-22 = GET `/offices`, A-23 = POST, A-24 = GET by id, A-25 = PUT, A-26 = DELETE; same order for the other groups).

## 3. Schedulers and batches
All three are off unless their `*_ENABLED` env var is true (`RES/application.conf:49,61,68`). Quartz RAMJobStore, no catch-up of missed runs (`RES/quartz.properties:7`).

| ID | Name | When it runs | What it changes | Source | Status | Confirmed by |
|---|---|---|---|---|---|---|
| B-01 | Recurrent schedules | `RECURRENT_SCHEDULES_CRON`, default Mon 01:00, JVM zone | For recurrent rows with `today < nextDate <= today+7`: insert schedule, attendance (NULL) for every non-deleted user, external-attendance row; advance `nextDate` by `repetitionDays` | API/schedulers/recurrentschedules/RSJob.kt:27-69, RCSchedulerTrigger.kt:22-37 | CONFIRMED (runs in production) | Tanguy Serrand, tech lead and app owner, 2026-11-26 |
| B-02 | Monthly report | `MONTHLY_REPORTS_CRON`, default 1st 02:00, JVM zone | No DB write; sends E-01 for the previous month | API/schedulers/monthlyreports/MRJob.kt:28-73, MRSchedulerTrigger.kt:22-39 | CONFIRMED (runs in production) | Tanguy Serrand, tech lead and app owner, 2026-11-26 |
| B-03 | Slack lunch reminders | `SLACKBOT_CRON`, default Mon+Tue 10:00 Europe/Amsterdam | Sends E-02 to users with unanswered attendances in today..today+4; writes `users.is_inactive` from Slack membership | API/slackbot/LunchReminderService.kt:29-100, schedulers/slackbot/SBSchedulerTrigger.kt:17-29 | CONFIRMED (runs in production) | Tanguy Serrand, tech lead and app owner, 2026-11-26 |

## 4. Files in and out
| ID | Name | Format | Partner | Timing | Source | Status | Confirmed by |
|---|---|---|---|---|---|---|---|
| F-01 | Monthly attendance workbook | xlsx, one sheet per week ("Week n"), per-city blocks of internal names, external count, total; "No attendants" sheet if empty | Admin (download via A-47) and finance (attachment of E-01) | On demand, and monthly via B-02 | API/persistence/services/ExcelService.kt:60-154, ReportService.kt:27-71 | CONFIRMED (consumer: finance, NL only; keep as legacy) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |

No files are read; nothing is written to disk.

## 5. Integrations
| ID | Name | Queue or external system | Direction | Source | Status | Confirmed by |
|---|---|---|---|---|---|---|
| I-01 | Keycloak | OIDC login in SPA; JWKS verification, issuer, audience, `roles` claim in API | in | API/Application.kt:109-113, 207-209; auth/KeycloakAuth.kt; FE/index.jsx:17-21 | CONFIRMED (used, keep as legacy) | Tanguy Serrand (tech lead and app owner), questionnaire 2026-12-01, records/2026-12-01-questionnaire-tanguy.md |
| I-02 | Slack Web API | `users.list`, `conversations.open`, `chat.postMessage` over HTTPS, bearer `slackbot.token` | out | API/slackbot/SlackApiClient.kt:52-101 | CONFIRMED (Q-3: reminders wanted, Monday and Tuesday; old external bot is off) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |
| I-03 | Slack interactivity | POST `/slack` (A-03), signed with `slackbot.signingSecret` | in | API/routes/SlackInteraction.kt:70-172 | CONFIRMED (Q-4: users answer by clicking the Slack message) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |
| I-04 | SMTP relay (Mailpace) | simple-java-mail, `mailer.*` | out | API/schedulers/monthlyreports/MRJob.kt:62-71, RES/application.conf:39-46 | CONFIRMED (Q-2: report emailed to finance; production SMTP values unknown, Q-6) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |

## 6. Emails and reports
| ID | Name | Who receives it | Trigger | Source | Status | Confirmed by |
|---|---|---|---|---|---|---|
| E-01 | Monthly report email | `EMAIL_RECIPIENTS` (default finance address in conf), from `monthly-report-email.from`; subject from config; plain-text body naming the month; F-01 attached as `report.xlsx` | B-02 | API/schedulers/monthlyreports/MRJob.kt:38-72 | CONFIRMED (consumer: finance, NL only; keep as legacy) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |
| E-02 | Slack lunch reminder DM | Users with unanswered attendance, active, not opted out | B-03 | API/slackbot/SlackMessages.kt:15-52, LunchReminderService.kt:51-77 | CONFIRMED (Monday reminder, Tuesday re-reminder if no reply) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |
| E-03 | Slack button acknowledgement | The clicker (replaces the DM): going / not going / error text with `publicUrl` | A-03 | API/slackbot/SlackMessages.kt:55-64, routes/SlackInteraction.kt:156-171 | CONFIRMED (users answer by clicking the Slack message) | Leonor (client, built the legacy), walkthrough 2026-11-27, records/2026-11-27-walkthrough-leonor.md with Tanguy Serrand |

## Manual workarounds and tribal knowledge
Reported by Tanguy Serrand (tech lead and app owner) on 2026-11-26, answered by Leonor in the walkthrough of 2026-11-27 (Q-4):
- Users answer a lunch either in the web app (S-04, via the URL) or by clicking the Slack message (A-03, E-03). CONFIRMED.
- Restarting the app to resend reminders was not mentioned in the answer. The code says a restart sends nothing until the next cron time (API/schedulers/slackbot/SBSchedulerTrigger.kt:24-29, RAMJobStore). Not treated as a workaround.

No other workaround known.

## What "correct" looks like
Critical interfaces, chosen by Tanguy Serrand (tech lead and app owner), 2026-11-26. Golden datasets are captured for these first:
1. Sign up / unsign: S-04, A-12, A-19 (and A-03 Slack buttons).
2. Who's joining counts: S-05, A-09, A-20, A-21.
3. Schedule generation: B-01, A-38 (attendance and external rows created).
4. Reminders and report: B-03, E-02, E-03, B-02, E-01, F-01, A-47.

Answers of 2026-11-27 (Leonor): report goes to finance, NL only; Tuesday re-reminder wanted for non-responders; otherwise keep the legacy behaviour (Q-2, Q-3). Golden datasets: see `golden/README.md`.

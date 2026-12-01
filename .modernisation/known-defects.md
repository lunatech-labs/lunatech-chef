# Known defects (kept on purpose)

Bugs found in the legacy system. They are reproduced by the new system so that parity stays provable. After go-live this list is the first improvement release.

Paths: `API/` = `src/main/com/lunatech/chef/api/`, `FE/` = `frontend/src/`. All found in step 1 by code reading (2026-11-26); none reproduced at runtime yet. "Suspected" = needs a golden case to prove it.

| ID | Behaviour | Impact | Where it lives | Found in step | Disposition |
|---|---|---|---|---|---|
| D-01 | A deleted user still logs in as their deleted account (lookup by email ignores `is_deleted`, cached forever); their email can never be reused. Email match is case-sensitive. | Deleted people keep access; a returning employee cannot be re-created | API/persistence/services/UsersService.kt:52-59; db/migration/V11 | 1 | keep |
| D-02 | Any exception other than IllegalArgumentException / DateTimeParseException reaching StatusPages gets no explicit response. | Client sees an undefined status (to capture) | API/Application.kt:183-193 | 1 | keep |
| D-03 | Multi-step writes without a transaction: menu insert/update, dish delete, attendance creation for all users, schedule creation (schedule + attendances + guest row). | Partial data after a failure (menu without dishes, lunch without sign-ups) | API/persistence/services/MenusService.kt:72-115; DishesService.kt:74-83; AttendancesService.kt:48-60; API/routes/Schedules.kt:49-74 | 1 | keep |
| D-04 | Any logged-in user can change any lunch's external-guest count via the API (UI hides it for non-admins). Any user can read any user's sign-ups (A-12). | Data integrity, privacy | API/Application.kt:240; API/routes/AttendancesWithScheduleInfo.kt:22-38 | 1 | keep (intent to confirm) |
| D-05 | A recurrent rule whose next date is today or earlier is never generated again (strict `>`), e.g. after a missed Monday run, a restart at 01:00, or a partial failure. No catch-up (RAMJobStore). | Lunches silently stop appearing | API/persistence/services/RecurrentSchedulesService.kt:41; RSJob.kt:27-69; RES quartz.properties:7 | 1 | keep. **Reproduced** in golden B-01 (rules at D and D-3 untouched) |
| D-06 | Deleting an office or a menu leaves its recurrent rules active, so the weekly job keeps generating lunches for a deleted office or menu. Suspected. | Ghost lunches and reminders | API/persistence/services/OfficesService.kt:60-106; MenusService.kt:117-163; RSJob.kt | 1 | keep |
| D-07 | `POST /schedules` returns 201/500 based only on the guest-row insert; the attendance insert result is ignored. | Wrong status to the client | API/routes/Schedules.kt:57-70 | 1 | keep |
| D-08 | Report: external guests per city per week = first row's value, not the sum over the week's lunches. The left join on external attendances can also duplicate rows. Suspected. | Under-counted guests in finance report | API/persistence/services/ExcelService.kt:84; ReportService.kt:36 | 1 | keep (Q-2 answered 2026-11-27 by Leonor: keep as legacy, review later IB-19). **Reproduced** in golden A-47/B-02: Rotterdam week 41 shows 2 guests, lunches had 2 and 5 |
| D-09 | Report sheet names use the JVM default locale's week numbering. | Sheet names differ by server locale | API/persistence/services/ExcelService.kt:26-29 | 1 | keep |
| D-10 | Report does not filter cancelled lunches or deleted users, but loses deleted users' rows entirely (their attendances are soft-deleted, R-011). `SELECT DISTINCT` can merge two identical rows. Null join values become today's date or "". | Report counts may be wrong in edge cases | API/persistence/services/ReportService.kt:38-58 | 1 | keep |
| D-11 | Slack `users.list` is called without pagination; members beyond the first page are not seen and are marked inactive (and not reminded). Suspected, depends on workspace size. | Users wrongly inactive | API/slackbot/SlackApiClient.kt:59-66; LunchReminderService.kt:85-99 | 1 | keep |
| D-12 | SPA converts picked dates with `toISOString()` (UTC): in CET a date can shift one day. Edit screen uses local date, add screen and filters do not. | Lunch planned on the wrong day | FE/components/admin/schedules/AddSchedule.jsx:21,29; ListSchedules.jsx:51-53; WhoIsJoining.jsx:27 | 1 | keep (reproduce first) |
| D-13 | Editing a recurrent schedule and choosing "Single event" sends `PUT /schedules/{recurrentUuid}`. | Edit silently fails | FE/redux/schedules/SchedulesActionCreators.js:154-170 | 1 | keep |
| D-14 | Edit-schedule screen shows the menus' edit error instead of the schedules' one. | Schedule edit errors never shown | FE/components/Main.jsx:338 | 1 | keep |
| D-15 | Who's joining shows "Loading" forever after an attendance fetch failure. | Stuck screen | FE/redux/schedules/SchedulesSlice.js:81-83 | 1 | keep |
| D-16 | Stray "Save" button in Who's joining calls undefined `handleSave`. | Throws if ever rendered and clicked | FE/components/WhoIsJoining.jsx:177-180 | 1 | keep |
| D-17 | Slack "Yes" click with a malformed `callback_id` records the answer but shows the error text. | Confusing feedback | API/routes/SlackInteraction.kt:147-166 | 1 | keep. **Reproduced** in golden A-03 `yes-bad-callback` + `after-clicks.db` |
| D-18 | User cache is filled before the provisioning transaction commits; a rollback leaves a phantom user in the cache. Suspected. | Ghost user until restart | API/persistence/services/UsersService.kt:71,146-147 | 1 | keep |
| D-19 | Queries do not filter cancelled schedules (my lunches, guest-count list) nor deleted/inactive users (who's joining). Not reproduced through the UI: every delete path also soft-deletes the attendances and guest rows, so only data changed outside the app would show it. | Cancelled lunches visible | API/persistence/services/AttendancesWithScheduleInfoService.kt:37-41; ExternalAttendancesWithScheduleInfoService.kt:36-38; SchedulesWithAttendanceInfoService.kt:62-81 | 1 | keep |
| D-20 | New users are enrolled in cancelled future lunches too. | Extra rows, no visible impact except D-19 | API/persistence/services/UsersService.kt:148-162 | 1 | keep |
| D-21 | `POST /offices` error responds with the exception object instead of its message. | Inconsistent, leaky error body | API/routes/Offices.kt:45 | 1 | keep |
| D-22 | Logout does not end the Keycloak session; filters and `userUuid` stay in localStorage for the next person on the browser. | Shared-device leak | FE/components/Main.jsx:179-184; FE/redux/LocalStorageKeys.js | 1 | keep |
| D-23 | Monthly report email attaches the xlsx with the old `.xls` MIME type. A-47 serves Base64 text with the xlsx content type. | Cosmetic; contract the SPA depends on | API/schedulers/monthlyreports/MRJob.kt:59; API/routes/Reports.kt:38-47 | 1 | keep |
| D-24 | Health check returns 200 without checking the database. | Outage not detected | API/routes/HealthCheck.kt:9 | 1 | keep |
| D-25 | `POST /attendances` inserts a second row for a user and lunch that already has one; "My lunches" then lists that lunch twice (once yes, once no answer). | Confusing list, double counts | API/routes/Attendances.kt:32-41; db/migration/V8 (no unique) | 1 | keep. **Reproduced** in golden A-12 `normal-final` |
| D-26 | `GET /` answers 500 with the absolute server path in the body when `frontend/build` is missing. | Path leak in a broken deploy only | API/Application.kt:225-226 | 1 | keep. Reproduced in golden A-01 |
| D-27 | Slack interaction body: `+` is not decoded as a space (`parseUrlEncodedParameters`), so a payload whose JSON has spaces outside strings fails with the error text. Real Slack sends compact JSON, so no known impact. | None known | API/routes/SlackInteraction.kt:130 | 1 | keep. Reproduced in golden A-03 `non-compact-json` |
| D-28 | When Slack rate-limits `users.list`, the reminder run is skipped entirely (no retry, error log only). Slack limits apps outside the Marketplace heavily. | A Monday or Tuesday reminder run can be lost silently | API/slackbot/SlackApiClient.kt:59-64; API/slackbot/LunchReminderService.kt:38-42 | 1 | keep. Seen in the first Slack capture 2026-12-01 (`Slack users.list failed: ratelimited`, log only) |
| D-29 | A user marked inactive who is back in Slack is not reminded in the run that reactivates them: the unanswered lunches are read before the activity sync. | Returning colleague misses one reminder round | API/slackbot/LunchReminderService.kt:30,49 vs API/persistence/services/AttendancesForSlackbotService.kt:50 | 1 | keep. **Reproduced** in golden B-03 `run1-member-inactive` |

## Documented exceptions

A fix the client signs off before go-live. One row per exception.

| Defect ID | Why | Signed by | Date |
|---|---|---|---|

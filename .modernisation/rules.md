# Business rules

Plain-language rules the legacy system applies. Each has a source and one worked example. `UNCONFIRMED` = read or inferred from code, not yet reviewed by the business. Nothing here is signed until a business owner reviews it (gate 1).

Paths: `API/` = `src/main/com/lunatech/chef/api/`, `FE/` = `frontend/src/`.

## Access and identity

| ID | Rule | Source | Worked example | Status |
|---|---|---|---|---|
| R-001 | A request is accepted only with a Keycloak token whose signature, issuer and audience (`lunachef` by default) are valid, whose `email_verified` is true and which carries an `email`. Otherwise: 401 "Token is not valid or has expired". | API/Application.kt:207-209; API/auth/KeycloakAuth.kt:53-54,72-74 | Token with `email_verified=false` calling `GET /offices` gets 401. | UNCONFIRMED |
| R-002 | A user is an administrator if and only if the token's `roles` claim contains `admin`. | API/auth/KeycloakAuth.kt:37-43,55 | `roles=["admin"]` sees the admin menu; no `roles` claim = normal user. | UNCONFIRMED |
| R-003 | The first time someone logs in, a user is created from the email: the part before `@`, split on `.`, each word capitalised, joined with spaces. No office, not opted out. | API/persistence/services/UsersService.kt:143-145,168-172 | `jane.doe@lunatech.nl` becomes user "Jane Doe", office empty. | UNCONFIRMED |
| R-004 | A newly created user is signed up "no answer yet" for every lunch dated today or later (all offices, including deleted lunches). | API/persistence/services/UsersService.kt:146-162 | Lunches exist on 25/11 and 27/11 and 28/11; Jane logs in for the first time on 27/11: she gets "no answer" rows for 27/11 and 28/11 only. | UNCONFIRMED |
| R-005 | Users are matched by exact email (case-sensitive), and a deleted user still matches: they keep logging in as their deleted account. | API/persistence/services/UsersService.kt:52-59; db/migration/V11 | Admin deletes Jane; Jane logs in again: `/me` returns her deleted profile, no new user is created. | UNCONFIRMED (see D-01) |
| R-006 | Reading is open to every logged-in user; creating, changing and deleting offices, dishes, menus, schedules and recurrent schedules needs admin (403 "Administrator rights required"). The report needs admin. Listing users and deleting users needs admin. | API/auth/AdminAuthorization.kt:29-50; API/Application.kt:243-252; API/routes/Users.kt:38,44,89 | Normal user `DELETE /dishes/{id}`: 403. Normal user `GET /dishes`: 200. | UNCONFIRMED |
| R-007 | A user may change only their own profile and their own attendances; an admin may change anyone's. A logged-in person who has never called `/me` cannot change anything. | API/auth/AdminAuthorization.kt:18-25; API/routes/Users.kt:69-83; API/routes/Attendances.kt:32-56 | User A `PUT /attendances/{B's row}`: 403. Admin: 200. | UNCONFIRMED |
| R-008 | Anyone logged in can change the external-guest count of any lunch (the web app only shows the field to admins). | API/Application.kt:240; API/routes/ExternalAttendances.kt:26-39; FE/components/WhoIsJoining.jsx:129 | Normal user `PUT /externalAttendances/{id}` `{attendancesCount:3}`: 200. | UNCONFIRMED (intent? see D-04) |

## Users

| ID | Rule | Source | Worked example | Status |
|---|---|---|---|---|
| R-010 | A user can change only their preferred office and "opt out of all lunches". Name and email never change in the app. | API/persistence/services/UsersService.kt:73-84 | `PUT /users/{id}` with a new name: name ignored. | UNCONFIRMED |
| R-011 | Deleting a user hides the user and all their sign-ups, past ones included, so they disappear from past monthly reports too. | API/persistence/services/UsersService.kt:98-119; ReportService.kt:48 | Jane attended 3 lunches in October; admin deletes her in November; the October report regenerated now no longer lists Jane. | UNCONFIRMED |
| R-012 | A user is "inactive" when the Slack reminder run does not find their email among active Slack members; it is reset when they are found again. Only that run changes it. Inactive users are hidden in the employee list unless "Show inactive" is ticked. | API/slackbot/LunchReminderService.kt:85-99; FE/components/admin/users/ListUsers.jsx:58 | Jane leaves Slack; next Monday 10:00 run marks her inactive. | CONFIRMED as legacy behaviour, review later IB-20 (Leonor, walkthrough 2026-11-27 with Tanguy Serrand) |

## Offices, dishes, menus

| ID | Rule | Source | Worked example | Status |
|---|---|---|---|---|
| R-020 | Deleting an office cancels its lunches dated after today (not today's), with their sign-ups and guest counts. Its recurring lunches keep running. | API/persistence/services/OfficesService.kt:60-106 | Delete Rotterdam on 26/11: lunches on 27/11 and later are cancelled; 26/11 stays; the weekly rule for Rotterdam still generates lunches. | UNCONFIRMED (see D-06) |
| R-021 | Deleting a menu cancels its lunches dated after today, with their sign-ups and guest counts. Recurring lunches using it keep running. | API/persistence/services/MenusService.kt:117-163 | Same as R-020 for a menu. | UNCONFIRMED |
| R-022 | Deleting a dish hides it and removes it from every menu, past ones included. | API/persistence/services/DishesService.kt:74-83 | Menu "Italian" had Pasta and Salad; delete Salad: "Italian" now shows Pasta only, also on past lunches. | UNCONFIRMED |
| R-023 | Lists of dishes, menus and users are sorted by name; offices and recurrent schedules are not sorted. | DishesService.kt:23-29; MenusService.kt:31-48; UsersService.kt:37-43; OfficesService.kt:26-31 | | UNCONFIRMED |

## Schedules (planned lunches)

| ID | Rule | Source | Worked example | Status |
|---|---|---|---|---|
| R-030 | Planning a lunch signs up every non-deleted user as "no answer yet", whatever their office, inactive or opt-out status, and creates a guest count of 0. | API/routes/Schedules.kt:53-70; API/persistence/services/AttendancesService.kt:48-60 | 40 users (10 in Paris), lunch planned in Rotterdam: 40 "no answer" rows. | UNCONFIRMED |
| R-031 | Cancelling a lunch cancels its sign-ups and guest count. | API/persistence/services/SchedulesService.kt:69-94 | | UNCONFIRMED |
| R-032 | Lunch lists show lunches from a given date (default today) onwards, newest first, optionally for one office. | API/persistence/services/SchedulesWithMenuInfoService.kt:34-56; FE/redux/schedules/SchedulesActionCreators.js:16-18 | Filter Paris from 01/12: Paris lunches dated 01/12 and later, latest at the top. | UNCONFIRMED |

## Recurring lunches

| ID | Rule | Source | Worked example | Status |
|---|---|---|---|---|
| R-040 | Creating a recurring lunch in the web app plans one lunch on the chosen date and a rule whose next date is the chosen date plus the repetition (7, 14, 21 or 28 days). | FE/components/admin/schedules/AddSchedule.jsx:22-29,104-118; FE/redux/schedules/SchedulesActionCreators.js:116-150 | Chosen Thursday 4/12, every 7 days: lunch on 4/12, rule next date 11/12. | UNCONFIRMED |
| R-041 | Every Monday at 01:00 (server time), each active rule whose next date is after today and at most 7 days away becomes a planned lunch (with R-030 sign-ups), and its next date moves forward by its repetition. | API/schedulers/recurrentschedules/RSJob.kt:27-69; RecurrentSchedulesService.kt:38-44 | Monday 8/12 run: rule with next date 11/12 creates lunch 11/12, next date becomes 18/12. | UNCONFIRMED |
| R-042 | A rule whose next date is today or in the past is never picked up again until an admin edits it. | API/persistence/services/RecurrentSchedulesService.kt:41 | Run of 8/12 missed; rule next date 11/12; run of 15/12 looks for 16/12..22/12: rule stuck forever. | UNCONFIRMED (see D-05) |
| R-043 | Generation ignores weekends, public holidays and existing lunches on the same day. | RSJob.kt:44-68 | | UNCONFIRMED |

## Attendance

| ID | Rule | Source | Worked example | Status |
|---|---|---|---|---|
| R-050 | A sign-up has three states: yes, no, no answer yet. The web app shows "no answer" as unticked, the same as "no". | db/migration/V8; API/persistence/schemas/Attendances.kt:23 | | UNCONFIRMED |
| R-051 | "My lunches" lists the user's sign-ups from today, newest first. | API/persistence/services/AttendancesWithScheduleInfoService.kt:28-75; FE/redux/attendance/AttendanceActionCreators.js:11 | | UNCONFIRMED |
| R-052 | Who's joining counts as attendees the sign-ups that are "yes" and not cancelled, listed by name; external guests are a separate number per lunch. | API/persistence/services/SchedulesWithAttendanceInfoService.kt:62-81 | 5 yes, 3 no, 2 no answer, guests 2: shows 5 attendees and 2 external. | UNCONFIRMED |

## Slack reminders

| ID | Rule | Source | Worked example | Status |
|---|---|---|---|---|
| R-060 | On Monday and Tuesday at 10:00 Amsterdam time, every user with a "no answer yet" sign-up for a lunch from today to 4 days later gets one Slack message per lunch, unless the user is inactive, deleted or opted out, or the lunch is cancelled. | API/slackbot/LunchReminderService.kt:26-83; AttendancesForSlackbotService.kt:44-52; application.conf:55 | Monday: lunches Tue and Thu, Jane answered neither: 2 messages. Tuesday: she answered Tue only: 1 message (Thu). | CONFIRMED (Tuesday re-reminder for non-responders wanted; Leonor, walkthrough 2026-11-27 with Tanguy Serrand) |
| R-061 | The Slack message says the day, the office city and the menu, with buttons "Yes, I'll be in {city}!" and "Nope." | API/slackbot/SlackMessages.kt:15-52 | | UNCONFIRMED |
| R-062 | Clicking a Slack button records yes or no and replaces the message with a confirmation that links to the web app. | API/routes/SlackInteraction.kt:118-171; SlackMessages.kt:55-64 | Click "Yes" for Rotterdam Thursday: "Great, see you in Rotterdam on Thursday! ..." | UNCONFIRMED |
| R-063 | Users whose email is not found in Slack are skipped (not messaged). | API/slackbot/LunchReminderService.kt:51-56 | | UNCONFIRMED |

## Monthly report

| ID | Rule | Source | Worked example | Status |
|---|---|---|---|---|
| R-070 | The report lists, for a calendar month, everyone who said yes to a lunch, grouped by week (one sheet per week) and by office city, with per city the number of internal attendees, external guests and total. | API/persistence/services/ReportService.kt:27-60; ExcelService.kt:60-154 | October: sheet "Week 40" block "Rotterdam: 12 internal attendees", "Rotterdam: 2 external attendees", "Total: 14". | UNCONFIRMED |
| R-071 | A person attending several lunches in the same week appears once per lunch, and is counted once per lunch. | API/persistence/services/ExcelService.kt:142-154 | Jane attends Tue and Thu: listed twice, counts 2. | UNCONFIRMED |
| R-072 | The external guests figure per city per week is the guest count of one lunch (the first of that week), not the weekly sum. | API/persistence/services/ExcelService.kt:84 | Guests 2 on Tue and 3 on Thu: report says 2. | UNCONFIRMED (see D-08) |
| R-073 | On the 1st of each month at 02:00 (server time) the previous month's report is emailed to the configured recipients as `report.xlsx`. | API/schedulers/monthlyreports/MRJob.kt:38-72; application.conf:67-72 | 1 December: November report sent. | UNCONFIRMED |
| R-074 | Admins can download the report for any month from January 2023 to the current month. | FE/components/admin/reports/MonthlyReports.jsx:19-37 | | UNCONFIRMED |

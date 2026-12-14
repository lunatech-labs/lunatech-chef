# Business rules

Validations, calculations, branching and workflow transitions, in plain language a business person can read. Read from the code, then reviewed by the business: a rule is `UNCONFIRMED` until the business expert has said it is right.

One section per lane. Write only in your own section. IDs carry the lane number: `R-2-05` is the fifth rule written by lane 2. Each rule has its source `file:line` and one worked example.

**Reviewed by the business:** Matheo Brise (business expert), 2026-12-14, R-1-01 to R-1-26. All were confirmed as correct, including no deadline for answering (R-1-03), "not answered" shown as "not joining" (R-1-02), enrolment in every office and of opted-out or inactive users (R-1-01, R-1-17), and Slack as the source of "inactive" (R-1-26). A confirmed rule describes today's behaviour. The defects it links to (D-1-…) stay defects, kept on purpose.

## Lane 1

Paths: `api/` = `src/main/com/lunatech/chef/api/`, `fe/` = `frontend/src/`. All rules confirmed by the business expert on 2026-12-14 (see above).

### Attendance (M-1-01)

- **R-1-01** (`CONFIRMED`) Every user has one attendance per planned lunch, with three states: not answered, joining, not joining. Planning a lunch creates "not answered" for every user. Source `api/routes/Schedules.kt:55-60`, `api/persistence/services/AttendancesService.kt:48-60`, `mig/V8__create_table_attendances.sql`.
  Example: 40 users, admin plans Rotterdam 2027-01-12 → 40 attendances, all not answered.
- **R-1-02** (`CONFIRMED`) Everywhere a person sees their own lunches, "not answered" is shown as "not joining". Source `api/persistence/schemas/Attendances.kt:23`, `api/persistence/services/AttendancesWithScheduleInfoService.kt:71`.
  Example: an attendance with no answer appears unticked on "Lunches I'm attending".
- **R-1-03** (`CONFIRMED`) A person may change only their own attendance; an admin may change anyone's. There is no deadline: an attendance can be changed for a past lunch. Source `api/routes/Attendances.kt:45-52`, `AttendancesService.kt:38-46`.
  Example: on 2027-01-13 Alice unticks the 2027-01-12 lunch → saved.
- **R-1-04** (`CONFIRMED`) "Lunches I'm attending" lists the person's lunches from today (UTC date in the browser) onward, optionally for one office, newest first. Source `fe/redux/attendance/AttendanceActionCreators.js:11-16`, `AttendancesWithScheduleInfoService.kt:28-74`.
  Example: at 00:30 in Amsterdam on 2027-01-12, the browser asks from 2027-01-11 (UTC), so yesterday's lunch still shows.
- **R-1-05** (`CONFIRMED`) "Who is joining" counts, per lunch, the people who said yes; deleted attendances do not count. Source `api/persistence/services/SchedulesWithAttendanceInfoService.kt:51-83`.
  Example: 12 yes, 5 no, 23 not answered → 12 shown.
- **R-1-06** (`CONFIRMED`) Every lunch has one guest count (people from outside), starting at 0. Any signed-in user may change it through the API; the screen offers it to admins only. Source `api/routes/Schedules.kt:61-66`, `api/routes/ExternalAttendances.kt:26`, `fe/components/WhoIsJoining.jsx:129,161`.
  Example: admin sets 3 guests → total for that lunch = yes count + 3.

### Planning (M-1-02)

- **R-1-07** (`CONFIRMED`) Only admins create, change or delete offices, dishes, menus, schedules and recurrent schedules. Every signed-in user can read them. Source `Application.kt:243-249`, `api/auth/AdminAuthorization.kt:44-48`.
  Example: a normal user `DELETE /dishes/{uuid}` → 403 "Administrator rights required".
- **R-1-08** (`CONFIRMED`) A dish has a name (≤100), a description (≤200) and eight dietary flags: vegetarian, halal, nuts, seafood, pork, beef, gluten-free, lactose-free. On update, a flag not sent becomes false. Source `mig/V2__create_table_dishes.sql:1-16`, `api/routes/Dishes.kt:23-34`.
  Example: update with only `{name: "Soup"}` → all eight flags false, description "".
- **R-1-09** (`CONFIRMED`) A menu is a name and a list of dishes. Changing a menu replaces its whole dish list. Source `api/persistence/services/MenusService.kt:72-115`.
  Example: menu [Soup, Bread] updated with [Salad] → [Salad].
- **R-1-10** (`CONFIRMED`) A lunch (schedule) is a menu, an office and a date. Several lunches may share an office and date. Source `mig/V5__create_table_schedules.sql`, `api/routes/Schedules.kt:49-73`.
  Example: two lunches in Rotterdam on 2027-01-12 are both accepted.
- **R-1-11** (`CONFIRMED`) When adding a lunch, the admin may repeat it every 7, 14, 21 or 28 days. That creates the first lunch now and a recurring rule whose next date is the first date plus the interval. Source `fe/components/admin/schedules/AddSchedule.jsx:22-29,103-119`, `fe/redux/schedules/SchedulesActionCreators.js:116-143`.
  Example: 2027-01-12 every 14 days → lunch on 2027-01-12, rule next date 2027-01-26.
- **R-1-12** (`CONFIRMED`) If the job is enabled (off by default; production setting unknown, Q-1-05), every Monday at 01:00 (server time), each recurring rule whose next date is after today and at most 7 days away becomes a lunch (with attendances and a guest count), and its next date moves forward by one interval. Source `api/schedulers/recurrentschedules/RSJob.kt:27-69`, `api/persistence/services/RecurrentSchedulesService.kt:31-44`, `application.conf:60-65`.
  Example: Monday 2027-01-18, rule next date 2027-01-19 every 7 days → lunch 2027-01-19, next date 2027-01-26. A rule with next date 2027-01-18 (today) is not picked.
- **R-1-13** (`CONFIRMED`) Deleting an office or a menu also cancels its lunches strictly after today, with their attendances and guest counts. Lunches today or earlier stay. Deleting a lunch cancels its attendances and guest count. Deleting a recurring rule leaves the lunches already made. Recurring rules of a deleted office or menu are **not** stopped and keep creating lunches (D-1-19). Source `api/persistence/services/OfficesService.kt:60-106`, `MenusService.kt:117-163`, `SchedulesService.kt:69-94`, `RecurrentSchedulesService.kt:77-87`.
  Example: office deleted on 2027-01-12 → its 2027-01-12 lunch remains, 2027-01-19 lunch disappears.
- **R-1-14** (`CONFIRMED`) Deleting a dish removes it from every menu. Source `api/persistence/services/DishesService.kt:74-83`.
  Example: delete Soup → menu [Soup, Bread] becomes [Bread].
- **R-1-15** (`CONFIRMED`) Nothing is ever erased: deleted offices, dishes, menus, lunches, users and attendances are flagged and hidden from lists, but still found by direct id. Source `api/persistence/services/*Service.kt` (`isDeleted eq false` in `getAll`, none in `getByUuid`), e.g. `OfficesService.kt:26-38`.
  Example: `GET /offices/{uuid}` of a deleted office → 200 with the office.

### Users (M-1-03)

- **R-1-16** (`CONFIRMED`) A person is an admin when Keycloak gives them the `admin` role of the `lunachef` client. Source `api/auth/KeycloakAuth.kt:37-43,55`.
  Example: member of group `backoffice` → admin (per CLAUDE.md; group mapping is Keycloak config).
- **R-1-17** (`CONFIRMED`) The first time a person opens the app, they are created with a name built from their email and no office, and they get a "not answered" attendance for every lunch from today on, in every office. Source `api/routes/Me.kt:53`, `api/persistence/services/UsersService.kt:136-173`.
  Example: `jane.van.dijk@lunatech.nl` → "Jane Van Dijk", enrolled in all upcoming lunches.
- **R-1-18** (`CONFIRMED`) A person can set their preferred office and opt out of all lunches; an admin can do it for anyone. Name and email cannot be changed. Source `api/routes/Users.kt:69-84`, `api/persistence/services/UsersService.kt:73-84`, `fe/components/UserProfile.jsx:60`.
  Example: Alice ticks "opt out" → `optOutLunches=true`; Slack reminders stop (R-1-24).
- **R-1-19** (`CONFIRMED`) Deleting a user also cancels all their attendances. A deleted user who logs in again stays deleted. Source `api/persistence/services/UsersService.kt:98-118,136-141`.
  Example: Bob deleted → his yes for next week no longer counts, and he also disappears from the reports of past months (D-1-21).

### Monthly report (M-1-04)

- **R-1-20** (`CONFIRMED`) The monthly report lists, for a calendar month, every lunch where at least one employee said yes (D-1-20), with the names of the people who said yes, the guest count and the total. Source `api/persistence/services/ReportService.kt:27-71`, `ExcelService.kt:83-112`.
  Example: Rotterdam 2027-01-12, 12 yes, 3 guests → `Rotterdam (2027-01-12): 12 internal attendees`, `...: 3 external attendees`, `Total: 15`.
- **R-1-21** (`CONFIRMED`) The report has one sheet per week ("Week N"), and within a week one block per city and date, ordered by city then date. An empty month gives one sheet "No attendants". Source `api/persistence/services/ExcelService.kt:27-29,64-91`.
  Example: January 2027 with lunches on the 5th and 12th → sheets "Week 1" and "Week 2" with an ISO locale such as en_NL, used for the capture; "Week 2" and "Week 3" with a US locale (D-1-08).
- **R-1-22** (`CONFIRMED`) If the job is enabled (off by default; production setting unknown, Q-1-05), on the 1st of each month at 02:00 (server time), the report for the previous month is emailed to finance. Source `api/schedulers/monthlyreports/MRJob.kt:38-71`, `application.conf:32-37,67-72`.
  Example: 2027-02-01 02:00 → email "Lunatech chef monthly report", body "...for the month of JANUARY", attachment `report.xlsx`.
- **R-1-23** (`CONFIRMED`) An admin can download the same report for any month from 2023 on. Source `api/routes/Reports.kt:28-47`, `fe/components/admin/reports/MonthlyReports.jsx:21-22`, `fe/redux/reports/ReportsActionCreators.js:5-35`.
  Example: pick 2026 / 11 → file "Lunatech Chef 11-2026 report.xlsx".

### Slack reminders (M-1-05)

- **R-1-24** (`CONFIRMED`) If the job is enabled (off by default; production setting unknown, Q-1-05), on Monday and Tuesday at 10:00 Amsterdam time, every person with an unanswered lunch between today and four days later gets one Slack message per lunch, unless they opted out, are inactive or deleted, or the lunch was cancelled. Source `api/slackbot/LunchReminderService.kt:25-81`, `api/persistence/services/AttendancesForSlackbotService.kt:44-52`, `application.conf:48-58`.
  Example: Monday, Alice has not answered Tuesday and Thursday → two messages; if she still has not answered Thursday on Tuesday, one more message.
- **R-1-25** (`CONFIRMED`) Answering a Slack message with "Yes"/"Nope" sets the attendance to joining / not joining, exactly like the checkbox. Source `api/routes/SlackInteraction.kt:137-170`.
  Example: click "Yes, I'll be in Rotterdam!" → attendance joining, reply "going" text.
- **R-1-26** (`CONFIRMED`) A person whose email is not an active Slack member becomes inactive (no reminders, hidden from the default user list); found again, they become active. Matching ignores case. This only happens on a run that has reminders to send. Source `api/slackbot/LunchReminderService.kt:31-34,44-50,85-99`.
  Example: Bob leaves Slack → next Monday run marks him inactive.

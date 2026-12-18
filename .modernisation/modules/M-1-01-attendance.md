# M-1-01 Attendance and sign-up

Lane 1. Paths: `api/` = `src/main/com/lunatech/chef/api/`, `fe/` = `frontend/src/`.

## Purpose
Lets a person say whether they will join each planned lunch, lets everyone see who joins, and lets admins record the number of external guests.

## Inventory items
S-03, S-04, A-13, A-14, A-15, A-16, A-10.

## Inputs
- `PUT /attendances/{uuid}` `{isAttending}` from the "Lunches I'm attending" checkbox (`fe/redux/attendance/AttendanceActionCreators.js:30-42`) and, indirectly, from Slack buttons (M-1-05).
- `POST /attendances` (no frontend caller found; `api/routes/Attendances.kt:32-42`).
- `PUT /externalAttendances/{uuid}` `{attendancesCount}` from the admin table on "Who is joining" (`fe/components/WhoIsJoining.jsx:129-180`).
- Query filters `fromdate` (ISO date) and `office` (UUID) on the read endpoints.

## Outputs
- `GET /attendancesWithScheduleInfo/{useruuid}`: the user's attendances with date, menu and office, newest first; an unanswered attendance is returned as `isAttending=false` (`api/persistence/services/AttendancesWithScheduleInfoService.kt:28-74`).
- `GET /schedulesWithAttendanceInfo`: per lunch, the list of attendees with `is_attending = true` (`api/persistence/services/SchedulesWithAttendanceInfoService.kt:29-84`).
- `GET /externalAttendancesWithScheduleInfo`: guest count per lunch (`api/persistence/services/ExternalAttendancesWithScheduleInfoService.kt:28-70`).

## Side effects
Updates `attendances.is_attending` or `external_attendances.attendances_count`. No messages.

## Data
`attendances` (`schedule_uuid`, `user_uuid`, `is_attending` nullable: null = not answered, `is_deleted`) `mig/V8`; `external_attendances` (`attendances_count` SMALLINT default 0) `mig/V9`. No unique key on (schedule, user).

## Dependencies
M-1-02 (attendance rows are created when a lunch is planned), M-1-03 (who may edit: `mayManageUser`, `api/auth/AdminAuthorization.kt:18-27`).

## Notable behaviours
- Attendance rows exist before anyone answers: one per user per lunch, created by planning (M-1-02) or at first login (M-1-03). The UI only toggles existing rows.
- A user may change only their own attendance unless admin (`api/routes/Attendances.kt:49`).
- No cut-off: past lunches can still be changed (no date check in `AttendancesService.update`, `api/persistence/services/AttendancesService.kt:38-46`; none in the frontend).
- Reading another user's attendances is allowed to any user (`api/routes/AttendancesWithScheduleInfo.kt:22-38`).
- Any signed-in user may change a guest count (`api/routes/ExternalAttendances.kt:26`, not wrapped in `adminOnlyWrites`, `Application.kt:240`); the UI shows the editor to admins only (`fe/components/WhoIsJoining.jsx:129`).
- Frontend: the checkbox updates immediately and calls the API; after success it calls `fetchSchedulesExternalAttendance`, which is not imported, so the success path throws and the UI records a failure (`fe/redux/attendance/AttendanceActionCreators.js:3,38`). D-1-01.
- Frontend date filters use `toISOString()` (UTC date) (`fe/redux/attendance/AttendanceActionCreators.js:11`, `fe/components/WhoIsJoining.jsx:27`).

## Size
Backend ~450 lines, frontend ~500 lines. One unit, or two (read side, write side).

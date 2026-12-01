# M-09 Who's joining and external guests

**Purpose.** Everyone sees how many people attend each lunch per office; an admin adds the number of external guests.

**Inventory items:** S-05, A-09, A-20, A-21.

| | |
|---|---|
| Inputs | `PUT /externalAttendances/{uuid}` `{attendancesCount}` (any user server-side; UI shows it to admins only) |
| Outputs | `GET /schedulesWithAttendanceInfo?fromdate&office`: schedules date desc, attendees = `is_attending = true` and attendance not deleted, ordered by name, full User objects; `GET /externalAttendancesWithScheduleInfo` |
| Side effects | Updates `external_attendances.attendances_count` (SMALLINT) |
| Dependencies | M-06, M-08 |

**Notable behaviours.** Attendee list includes deleted and inactive users (SchedulesWithAttendanceInfoService.kt:62-81). SPA input min 0 max 9999. Loading spinner can stick after a failure (FE/redux/schedules/SchedulesSlice.js:81-83).

**Source.** API/routes/SchedulesWithAttendanceInfo.kt, ExternalAttendances.kt, ExternalAttendancesWithScheduleInfo.kt, API/persistence/services/SchedulesWithAttendanceInfoService.kt, ExternalAttendances*Service.kt, FE/components/WhoIsJoining.jsx.

**Size.** Small.

# M-08 Attendance: my lunches

**Purpose.** A user sees upcoming lunches and says yes or no.

**Inventory items:** S-04, A-12, A-18, A-19.

| | |
|---|---|
| Inputs | `PUT /attendances/{uuid}` `{isAttending}` (owner or admin) |
| Outputs | `GET /attendancesWithScheduleInfo/{user}?fromdate&office`: user's non-deleted attendances, `date >= fromdate`, date desc, `isAttending` NULL shown as false |
| Side effects | Updates `attendances.is_attending` |
| Dependencies | M-01, M-06 |

**Notable behaviours.**
- NULL (no answer) and false (declined) look the same in the web app (schemas/Attendances.kt:23, AttendancesWithScheduleInfoService.kt:71) but differ for reminders (M-11).
- The SPA always asks from today (UTC) (FE/redux/attendance/AttendanceActionCreators.js:11). Checkbox saves immediately with optimistic update.
- Any user can read any user's attendances (no ownership check on A-12).
- Deleted schedules are not filtered out of this list (AttendancesWithScheduleInfoService.kt:37-41).

**Source.** API/routes/Attendances.kt, AttendancesWithScheduleInfo.kt, API/persistence/services/AttendancesService.kt, AttendancesWithScheduleInfoService.kt, FE/components/ListMealsForUser.jsx, FE/redux/attendance/*.

**Size.** Small.

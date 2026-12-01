# M-06 Single schedules

**Purpose.** Admin plans a lunch (menu, office, date); every user gets an unanswered attendance row.

**Inventory items:** S-16 (single part), S-17, S-18 (single part), A-07, A-08, A-37..A-41.

| | |
|---|---|
| Inputs | `{menuUuid, date, officeUuid}` |
| Outputs | `GET /schedulesWithMenusInfo?fromdate&office`: non-deleted, `date >= fromdate`, optional office, **date desc**; `GET /schedules`: date asc |
| Side effects | POST: insert schedule, one attendance (NULL) per non-deleted user (all offices, inactive and opted-out included), one external-attendance row (count 0). No transaction. Status 201/500 depends only on the external-row insert (routes/Schedules.kt:49-74). DELETE: soft-delete schedule + its attendances + external attendances, in a transaction (SchedulesService.kt:69-94) |
| Dependencies | M-02 users, M-05 menus, M-03 offices, M-08, M-09 |

**Notable behaviours.** The SPA computes the date with `toISOString()` (UTC), so a date picked near midnight in CET can shift a day (FE/components/admin/schedules/AddSchedule.jsx:21). Edit uses a local-date helper (EditSchedule.jsx:114-119). See D-12.

**Source.** API/routes/Schedules.kt, SchedulesWithMenusInfo.kt, API/persistence/services/SchedulesService.kt, SchedulesWithMenuInfoService.kt, AttendancesService.kt:48-60, FE/components/admin/schedules/*, FE/redux/schedules/SchedulesActionCreators.js:100-224.

**Size.** Medium. Split line: backend API vs admin screens.

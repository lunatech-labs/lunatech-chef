# M-07 Recurrent schedules and the weekly generation job

**Purpose.** Admin defines a repeating lunch; every Monday a job turns the rules due in the next 7 days into concrete schedules.

**Inventory items:** S-16/S-18 (recurrent part), S-17 (repetition), A-10, A-11, A-42..A-46, B-01.

| | |
|---|---|
| Inputs | `{menuUuid, officeUuid, repetitionDays, nextDate}`; cron `RECURRENT_SCHEDULES_CRON` (default Mon 01:00, JVM zone) |
| Outputs | `GET /recurrentSchedulesWithMenusInfo?office`: non-deleted, no ordering |
| Side effects | B-01 per due rule (`today < nextDate <= today+7`): insert schedule (date = nextDate), attendances for all non-deleted users, external row, then `nextDate += repetitionDays`. No transaction; an exception aborts the remaining rules (RSJob.kt:27-69) |
| Dependencies | M-06 (same insert path as POST /schedules), Quartz |

**Notable behaviours.**
- Creating a recurring lunch in the SPA creates a single schedule on the chosen date **and** a rule with `nextDate = date + repetition` (FE/redux/schedules/SchedulesActionCreators.js:116-150, AddSchedule.jsx:22-29). Repetition choices: 7, 14, 21, 28 days.
- Strict lower bound: a rule whose `nextDate <= today` is never picked again (RecurrentSchedulesService.kt:41). See D-05.
- No weekend, holiday or duplicate handling.
- Deleting a rule keeps already generated schedules.

**Source.** API/routes/RecurrentSchedules.kt, RecurrentSchedulesWithMenusInfo.kt, API/persistence/services/RecurrentSchedulesService.kt, RecurrentSchedulesWithMenuInfoService.kt, API/schedulers/recurrentschedules/*, RES/quartz.properties.

**Size.** Medium. Split line: CRUD vs job.

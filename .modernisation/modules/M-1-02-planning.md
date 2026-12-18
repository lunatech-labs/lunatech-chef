# M-1-02 Planning: offices, dishes, menus, schedules, recurrent schedules

Lane 1. Paths: `api/` = `src/main/com/lunatech/chef/api/`, `fe/` = `frontend/src/`.

## Purpose
Admins describe where lunches happen (offices), what can be served (dishes, menus) and when (schedules, recurrent schedules). Planning a lunch enrols every user as "not answered".

## Inventory items
S-06, S-07, S-08, S-09, A-04 to A-09, A-11, A-12, B-01.

## Inputs
Admin forms (`fe/components/admin/{offices,dishes,menus,schedules}/`), CRUD endpoints (`api/routes/{Offices,Dishes,Menus,Schedules,RecurrentSchedules}.kt`), the weekly recurrent job (`api/schedulers/recurrentschedules/RSJob.kt:27-69`).

## Outputs
Lists and details through the CRUD GETs and the `...WithMenusInfo` / `menusWithDishesInfo` views (`api/persistence/services/SchedulesWithMenuInfoService.kt`, `RecurrentSchedulesWithMenuInfoService.kt`, `MenusWithDishesNamesService.kt`). Dates are serialised by Jackson `JavaTimeModule` as `[y,m,d]` arrays (`Application.kt:196-201`, read by `fe/components/shared/Functions.js`).

## Side effects
- `POST /schedules`: inserts the schedule, then one attendance (not answered) per non-deleted user, then one guest-count row; no transaction (`api/routes/Schedules.kt:49-73`, `api/persistence/services/AttendancesService.kt:48-60`).
- Recurrent job: same three inserts for each rule due in the next week, then moves `next_date` forward (`RSJob.kt:41-64`).
- Deletes are soft (`is_deleted`) and cascade:
  - office: its schedules strictly after today, their attendances and guest rows (`api/persistence/services/OfficesService.kt:60-106`);
  - menu: its schedules strictly after today, their attendances and guest rows (`MenusService.kt:117-163`);
  - schedule: its attendances and guest row (`SchedulesService.kt:69-94`);
  - dish: soft-deleted, and its menu links are hard-deleted, no transaction (`DishesService.kt:74-83`);
  - recurrent schedule: soft-deleted only (`RecurrentSchedulesService.kt:77-87`).
  - an office or menu delete does not touch its recurring rules, which keep creating lunches (D-1-19).

## Data
`offices` V1, `dishes` V2 (8 dietary flags), `menus` V3, `dishes_on_menus` V4 (no key), `schedules` V5 (no unique (office, date)), `recurrent_schedules` V6 (`repetition_days`, `next_date`).

## Dependencies
M-1-01 (attendance and guest rows), M-1-03 (admin check), M-1-06 (Quartz, config).

## Notable behaviours
- Writes need admin; reads of the raw CRUD lists are open to every signed-in user (`Application.kt:243-249`).
- Adding a schedule with a repetition (7/14/21/28 days) makes the frontend call `POST /schedules` then `POST /recurrentschedules` with `nextDate = date + N` (`fe/components/admin/schedules/AddSchedule.jsx:22-29`, `fe/redux/schedules/SchedulesActionCreators.js:116-143`).
- The recurrent job picks rules with `next_date > today AND next_date <= today+7` (`RecurrentSchedulesService.kt:31-44` with `RSJob.kt:29-41`), advances each by one repetition per run, and uses the JVM time zone.
- Enrolment at planning time includes inactive and opted-out users (`AttendancesService.kt:48-60` uses `UsersService.getAll`, which filters only deleted users).
- `POST /schedules` answers 201 only if the guest row insert returns > 0 (`api/routes/Schedules.kt:70`); `POST /menus` answers 201 only if the dish-link count equals the list size (`api/routes/Menus.kt:43`).
- `PUT /dishes/{uuid}`: every boolean defaults to false if missing (`api/routes/Dishes.kt:23-34`).

## Size
Backend ~1,300 lines, frontend ~1,800 lines. Oversized: split into offices+dishes+menus (catalogue) and schedules+recurrent schedules+job (calendar).

# M-03 Offices

**Purpose.** Admin CRUD of offices (city, country).

**Inventory items:** S-07, S-08, S-09, A-22..A-26.

| | |
|---|---|
| Inputs | `{city, country}` (max 50 chars each in DB, V1) |
| Outputs | `GET /offices`: non-deleted, no ordering |
| Side effects | Delete (one transaction): soft-delete office, its schedules with `date > today`, and their attendances and external attendances (OfficesService.kt:60-106). Recurrent schedules and users' office are untouched |
| Dependencies | schedules, attendances, external_attendances |

**Notable behaviours.** `POST /offices` error body is the exception object, not its message (routes/Offices.kt:45). Today's and past schedules of a deleted office remain.

**Source.** API/routes/Offices.kt, API/persistence/services/OfficesService.kt, FE/components/admin/offices/*, FE/redux/offices/*.

**Size.** Small.

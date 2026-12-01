# M-05 Menus

**Purpose.** Admin CRUD of menus (a name and a set of dishes).

**Inventory items:** S-13, S-14, S-15, A-05, A-06, A-32..A-36.

| | |
|---|---|
| Inputs | `{name, dishesUuids: [uuid]}` |
| Outputs | `GET /menus`, `GET /menusWithDishesInfo`: non-deleted, ordered by name, with dishes |
| Side effects | Insert/update write `dishes_on_menus` (update = delete all + re-insert), not transactional. Delete = soft delete + cascade to schedules with `date > today` and their attendances/external attendances (MenusService.kt:117-163). Recurrent schedules untouched |
| Dependencies | M-04, schedules |

**Notable behaviours.** POST returns 201 only if inserted dish rows == `dishesUuids.size`, else 500 (routes/Menus.kt:39-53). Dish list does not filter deleted dishes (MenusWithDishesNamesService.kt:30-34) but relies on the hard delete in M-04. N+1 queries.

**Source.** API/routes/Menus.kt, MenusWithDishesInfo.kt, API/persistence/services/MenusService.kt, MenusWithDishesNamesService.kt, FE/components/admin/menus/*.

**Size.** Small.

# M-04 Dishes

**Purpose.** Admin CRUD of dishes with eight dietary flags.

**Inventory items:** S-10, S-11, S-12, A-27..A-31.

| | |
|---|---|
| Inputs | `{name, description="", isVegetarian, isHalal, hasNuts, hasSeafood, hasPork, hasBeef, isGlutenFree, isLactoseFree}` (flags default false) |
| Outputs | `GET /dishes`: non-deleted, ordered by name |
| Side effects | Delete: **hard-delete** its `dishes_on_menus` rows first (inside the Ktorm update builder, so before the update), then soft-delete the dish; not in a transaction; runs even for an unknown uuid, which then answers 500 (DishesService.kt:74-83; order corrected 2026-12-03 from the step 2 review) |
| Dependencies | dishes_on_menus (M-05) |

**Notable behaviours.** Frontend limits name to 60 and description to 200 chars (FE/components/admin/dishes/AddDish.jsx); DB allows name 100.

**Source.** API/routes/Dishes.kt, API/persistence/services/DishesService.kt, FE/components/admin/dishes/*.

**Size.** Small.

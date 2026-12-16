//! `MenusWithDishesNamesService.kt`: menus with their dishes in full (read only).

use sqlx::PgPool;
use uuid::Uuid;

use super::StoreError;
use super::dishes::DishRow;
use super::menus::MenuRow;
use crate::domain::dish::Dish;
use crate::domain::menu::MenuWithDishes;

/// The dishes of a menu: `dishes_on_menus` left join `dishes`, **no `ORDER BY`** (the database's
/// order; `parity.md` masks it). `dish_uuid` is NOT NULL with a foreign key (V4), so a row without
/// its dish cannot exist: the left join is the legacy's and its NULL case is unreachable. A dish
/// deleted after the menu was made is no longer on it (the dish delete removes the association),
/// but one deleted **before** it is joined in with `is_deleted = true`.
async fn dishes_of(pool: &PgPool, menu: Uuid) -> Result<Vec<Dish>, StoreError> {
    let rows: Vec<DishRow> = sqlx::query_as(
        "SELECT d.uuid, d.name, d.description, d.is_vegetarian, d.is_halal, d.has_nuts, d.has_seafood, d.has_pork, d.has_beef, d.is_gluten_free, d.is_lactose_free, d.is_deleted FROM dishes_on_menus m LEFT JOIN dishes d ON m.dish_uuid = d.uuid WHERE m.menu_uuid = $1",
    )
    .bind(menu)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(Dish::from).collect())
}

/// `getAll` (`MenusWithDishesNamesService.kt:21-37`): not deleted, `ORDER BY name ASC`.
pub async fn get_all(pool: &PgPool) -> Result<Vec<MenuWithDishes>, StoreError> {
    let menus: Vec<MenuRow> = sqlx::query_as(
        "SELECT uuid, name, is_deleted FROM menus WHERE is_deleted = false ORDER BY name ASC",
    )
    .fetch_all(pool)
    .await?;
    let mut out = Vec::with_capacity(menus.len());
    for m in menus {
        out.push(MenuWithDishes {
            dishes: dishes_of(pool, m.uuid).await?,
            uuid: m.uuid,
            name: m.name,
        });
    }
    Ok(out)
}

/// `getByUuid` (`MenusWithDishesNamesService.kt:39-58`): **no `is_deleted` filter** (R-1-15).
pub async fn get_by_uuid(pool: &PgPool, uuid: Uuid) -> Result<Option<MenuWithDishes>, StoreError> {
    let menu: Option<MenuRow> =
        sqlx::query_as("SELECT uuid, name, is_deleted FROM menus WHERE uuid = $1")
            .bind(uuid)
            .fetch_optional(pool)
            .await?;
    match menu {
        None => Ok(None),
        Some(m) => Ok(Some(MenuWithDishes {
            dishes: dishes_of(pool, m.uuid).await?,
            uuid: m.uuid,
            name: m.name,
        })),
    }
}

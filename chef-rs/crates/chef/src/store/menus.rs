//! `MenusService.kt`: one function per legacy service operation. Only `delete` has a transaction;
//! `insert` and `update` are several statements that a failure leaves half done (D-1-13).

use chrono::NaiveDate;
use sqlx::PgPool;
use uuid::Uuid;

use super::StoreError;
use super::cascade::{Owner, cancel_lunches_after};
use crate::domain::menu::MenuWithDishesUuid;
use crate::domain::requests::UpdatedMenu;

/// The columns read from `menus`, by name (all NOT NULL, V3).
#[derive(sqlx::FromRow)]
pub(super) struct MenuRow {
    pub(super) uuid: Uuid,
    pub(super) name: String,
    pub(super) is_deleted: bool,
}

/// The message Kotlin's parameter check gives for a `null` dish uuid in a `POST /menus` list
/// (`DishOnMenu(menuUuid, dishUuid = null)`): no golden or oracle pins the text, so it is a
/// constant here and the tests compare the status and the type only.
pub const NULL_DISH_MESSAGE: &str = "Parameter specified as non-null is null: method com.lunatech.chef.api.domain.DishOnMenu.<init>, parameter dishUuid";

async fn dishes_of(pool: &PgPool, menu: Uuid) -> Result<Vec<Uuid>, StoreError> {
    // no ORDER BY, as the legacy: the database's order (`parity.md` masks it)
    let rows: Vec<(Uuid,)> =
        sqlx::query_as("SELECT dish_uuid FROM dishes_on_menus WHERE menu_uuid = $1")
            .bind(menu)
            .fetch_all(pool)
            .await?;
    Ok(rows.into_iter().map(|(d,)| d).collect())
}

/// `getAll` (`MenusService.kt:27-44`): not deleted, `ORDER BY name ASC`, each with its dishes.
pub async fn get_all(pool: &PgPool) -> Result<Vec<MenuWithDishesUuid>, StoreError> {
    let menus: Vec<MenuRow> = sqlx::query_as(
        "SELECT uuid, name, is_deleted FROM menus WHERE is_deleted = false ORDER BY name ASC",
    )
    .fetch_all(pool)
    .await?;
    let mut out = Vec::with_capacity(menus.len());
    for m in menus {
        out.push(MenuWithDishesUuid {
            dishes_uuids: dishes_of(pool, m.uuid).await?,
            uuid: m.uuid,
            name: m.name,
            is_deleted: m.is_deleted,
        });
    }
    Ok(out)
}

/// `getByUuid` (`MenusService.kt:46-63`): **no `is_deleted` filter** (R-1-15).
pub async fn get_by_uuid(
    pool: &PgPool,
    uuid: Uuid,
) -> Result<Option<MenuWithDishesUuid>, StoreError> {
    let menu: Option<MenuRow> =
        sqlx::query_as("SELECT uuid, name, is_deleted FROM menus WHERE uuid = $1")
            .bind(uuid)
            .fetch_optional(pool)
            .await?;
    match menu {
        None => Ok(None),
        Some(m) => Ok(Some(MenuWithDishesUuid {
            dishes_uuids: dishes_of(pool, m.uuid).await?,
            uuid: m.uuid,
            name: m.name,
            is_deleted: m.is_deleted,
        })),
    }
}

/// `insert` (`MenusService.kt:65-83`): the menu row first, then one row per dish **in order**, no
/// transaction: a dish that does not exist (foreign key) or a `null` element stops the loop with
/// the menu and the dishes before it already written. The number of dishes inserted.
pub async fn insert(
    pool: &PgPool,
    uuid: Uuid,
    name: &str,
    dishes: &[Option<Uuid>],
) -> Result<usize, StoreError> {
    sqlx::query("INSERT INTO menus (uuid, name, is_deleted) VALUES ($1, $2, false)")
        .bind(uuid)
        .bind(name)
        .execute(pool)
        .await?;
    let mut inserted = 0;
    for dish in dishes {
        let Some(dish) = dish else {
            return Err(StoreError(NULL_DISH_MESSAGE.to_owned()));
        };
        sqlx::query("INSERT INTO dishes_on_menus (menu_uuid, dish_uuid) VALUES ($1, $2)")
            .bind(uuid)
            .bind(dish)
            .execute(pool)
            .await?;
        inserted += 1;
    }
    Ok(inserted)
}

/// `update` (`MenusService.kt:85-105`): set the name (no `is_deleted` filter); **only when that
/// updated one row**, remove every association and insert the new ones one by one, no
/// transaction. A `null` element is not a Kotlin check here: `NULL` is sent and the database's
/// NOT NULL violation comes back, the name already set and the old dishes already gone. Returns
/// the name's rows updated.
pub async fn update(pool: &PgPool, uuid: Uuid, menu: &UpdatedMenu) -> Result<u64, StoreError> {
    let done = sqlx::query("UPDATE menus SET name = $1 WHERE uuid = $2")
        .bind(&menu.name)
        .bind(uuid)
        .execute(pool)
        .await?;
    let updated = done.rows_affected();
    if updated == 1 {
        sqlx::query("DELETE FROM dishes_on_menus WHERE menu_uuid = $1")
            .bind(uuid)
            .execute(pool)
            .await?;
        for dish in &menu.dishes_uuids {
            sqlx::query("INSERT INTO dishes_on_menus (menu_uuid, dish_uuid) VALUES ($1, $2)")
                .bind(uuid)
                .bind(*dish)
                .execute(pool)
                .await?;
        }
    }
    Ok(updated)
}

/// `delete` (`MenusService.kt:107-163`): one transaction, the shared cascade first and the menu
/// row after it (the legacy order); the **menu** rows updated (0 or 1).
pub async fn delete(pool: &PgPool, uuid: Uuid, today: NaiveDate) -> Result<u64, StoreError> {
    let mut tx = pool.begin().await?;
    cancel_lunches_after(&mut tx, Owner::Menu, uuid, today).await?;
    let done = sqlx::query("UPDATE menus SET is_deleted = true WHERE uuid = $1")
        .bind(uuid)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(done.rows_affected())
}

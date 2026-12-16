//! `DishesService.kt`: one function per legacy service operation. No transaction anywhere (D-1-13).

use sqlx::PgPool;
use uuid::Uuid;

use super::StoreError;
use crate::domain::dish::Dish;
use crate::domain::requests::UpdatedDish;

/// The columns read, by name (all NOT NULL, V2). Also the shape of a dish joined from a menu.
#[derive(sqlx::FromRow)]
pub(super) struct DishRow {
    pub(super) uuid: Uuid,
    pub(super) name: String,
    pub(super) description: String,
    pub(super) is_vegetarian: bool,
    pub(super) is_halal: bool,
    pub(super) has_nuts: bool,
    pub(super) has_seafood: bool,
    pub(super) has_pork: bool,
    pub(super) has_beef: bool,
    pub(super) is_gluten_free: bool,
    pub(super) is_lactose_free: bool,
    pub(super) is_deleted: bool,
}

impl From<DishRow> for Dish {
    fn from(r: DishRow) -> Dish {
        Dish {
            uuid: r.uuid,
            name: r.name,
            description: r.description,
            is_vegetarian: r.is_vegetarian,
            is_halal: r.is_halal,
            has_nuts: r.has_nuts,
            has_seafood: r.has_seafood,
            has_pork: r.has_pork,
            has_beef: r.has_beef,
            is_gluten_free: r.is_gluten_free,
            is_lactose_free: r.is_lactose_free,
            is_deleted: r.is_deleted,
        }
    }
}

/// `getAll` (`DishesService.kt:25-31`): not deleted, `ORDER BY name ASC` (the database's collation).
pub async fn get_all(pool: &PgPool) -> Result<Vec<Dish>, StoreError> {
    let rows: Vec<DishRow> = sqlx::query_as(
        "SELECT uuid, name, description, is_vegetarian, is_halal, has_nuts, has_seafood, has_pork, has_beef, is_gluten_free, is_lactose_free, is_deleted FROM dishes WHERE is_deleted = false ORDER BY name ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(Dish::from).collect())
}

/// `getByUuid` (`DishesService.kt:33-38`): **no `is_deleted` filter** (R-1-15).
pub async fn get_by_uuid(pool: &PgPool, uuid: Uuid) -> Result<Option<Dish>, StoreError> {
    let row: Option<DishRow> = sqlx::query_as(
        "SELECT uuid, name, description, is_vegetarian, is_halal, has_nuts, has_seafood, has_pork, has_beef, is_gluten_free, is_lactose_free, is_deleted FROM dishes WHERE uuid = $1",
    )
    .bind(uuid)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(Dish::from))
}

/// `insert` (`DishesService.kt:40-56`): the rows inserted (1, or an exception).
pub async fn insert(pool: &PgPool, d: &Dish) -> Result<u64, StoreError> {
    let done = sqlx::query(
        "INSERT INTO dishes (uuid, name, description, is_vegetarian, is_halal, has_nuts, has_seafood, has_pork, has_beef, is_gluten_free, is_lactose_free, is_deleted) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(d.uuid)
    .bind(&d.name)
    .bind(&d.description)
    .bind(d.is_vegetarian)
    .bind(d.is_halal)
    .bind(d.has_nuts)
    .bind(d.has_seafood)
    .bind(d.has_pork)
    .bind(d.has_beef)
    .bind(d.is_gluten_free)
    .bind(d.is_lactose_free)
    .bind(d.is_deleted)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// `update` (`DishesService.kt:58-77`): all ten columns set (a field the request left out is its
/// Kotlin default, D-1-12), no `is_deleted` filter; the rows updated.
pub async fn update(pool: &PgPool, uuid: Uuid, d: &UpdatedDish) -> Result<u64, StoreError> {
    let done = sqlx::query(
        "UPDATE dishes SET name = $1, description = $2, is_vegetarian = $3, is_halal = $4, has_nuts = $5, has_seafood = $6, has_pork = $7, has_beef = $8, is_gluten_free = $9, is_lactose_free = $10 WHERE uuid = $11",
    )
    .bind(&d.name)
    .bind(&d.description)
    .bind(d.is_vegetarian)
    .bind(d.is_halal)
    .bind(d.has_nuts)
    .bind(d.has_seafood)
    .bind(d.has_pork)
    .bind(d.has_beef)
    .bind(d.is_gluten_free)
    .bind(d.is_lactose_free)
    .bind(uuid)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// `delete` (`DishesService.kt:79-83`): **two statements, no transaction, in this order** (Ktorm
/// runs the `update` lambda first): the dish leaves every menu (R-1-14), then it is flagged. The
/// return value is the **dish** rows updated (0 or 1).
pub async fn delete(pool: &PgPool, uuid: Uuid) -> Result<u64, StoreError> {
    sqlx::query("DELETE FROM dishes_on_menus WHERE dish_uuid = $1")
        .bind(uuid)
        .execute(pool)
        .await?;
    let done = sqlx::query("UPDATE dishes SET is_deleted = true WHERE uuid = $1")
        .bind(uuid)
        .execute(pool)
        .await?;
    Ok(done.rows_affected())
}

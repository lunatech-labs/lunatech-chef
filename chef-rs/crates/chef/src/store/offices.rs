//! `OfficesService.kt`: one function per legacy service operation, with the legacy's transaction
//! boundary (only `delete` has one).

use chrono::NaiveDate;
use sqlx::PgPool;
use uuid::Uuid;

use super::StoreError;
use super::cascade::{Owner, cancel_lunches_after};
use crate::domain::office::Office;
use crate::domain::requests::UpdatedOffice;

/// The columns read, by name (all four are NOT NULL, V1).
#[derive(sqlx::FromRow)]
struct OfficeRow {
    uuid: Uuid,
    city: String,
    country: String,
    is_deleted: bool,
}

impl From<OfficeRow> for Office {
    fn from(r: OfficeRow) -> Office {
        Office {
            uuid: r.uuid,
            city: r.city,
            country: r.country,
            is_deleted: r.is_deleted,
        }
    }
}

/// `getAll` (`OfficesService.kt:26-31`): the offices not deleted, **no `ORDER BY`** (the order is
/// PostgreSQL's; `parity.md` masks it).
pub async fn get_all(pool: &PgPool) -> Result<Vec<Office>, StoreError> {
    let rows: Vec<OfficeRow> = sqlx::query_as(
        "SELECT uuid, city, country, is_deleted FROM offices WHERE is_deleted = false",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(Office::from).collect())
}

/// `getByUuid` (`OfficesService.kt:33-38`): **no `is_deleted` filter** (R-1-15, a deleted office
/// is still found by its id).
pub async fn get_by_uuid(pool: &PgPool, uuid: Uuid) -> Result<Option<Office>, StoreError> {
    let row: Option<OfficeRow> =
        sqlx::query_as("SELECT uuid, city, country, is_deleted FROM offices WHERE uuid = $1")
            .bind(uuid)
            .fetch_optional(pool)
            .await?;
    Ok(row.map(Office::from))
}

/// `insert` (`OfficesService.kt:40-46`): the rows inserted (always 1).
pub async fn insert(pool: &PgPool, office: &Office) -> Result<u64, StoreError> {
    let done = sqlx::query(
        "INSERT INTO offices (uuid, city, country, is_deleted) VALUES ($1, $2, $3, $4)",
    )
    .bind(office.uuid)
    .bind(&office.city)
    .bind(&office.country)
    .bind(office.is_deleted)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// `update` (`OfficesService.kt:48-59`): city and country where the uuid matches, **no
/// `is_deleted` filter**, no transaction; the rows updated.
pub async fn update(pool: &PgPool, uuid: Uuid, office: &UpdatedOffice) -> Result<u64, StoreError> {
    let done = sqlx::query("UPDATE offices SET city = $1, country = $2 WHERE uuid = $3")
        .bind(&office.city)
        .bind(&office.country)
        .bind(uuid)
        .execute(pool)
        .await?;
    Ok(done.rows_affected())
}

/// `delete` (`OfficesService.kt:60-106`): in one transaction, cancel the office's lunches after
/// `today` (the legacy's `LocalDate.now()`, here the injected clock's date) and then flag the
/// office; returns the **office** rows updated (0 or 1), a count of 0 still commits. The legacy
/// runs the cascade first (Ktorm evaluates the `update` lambda before the statement).
pub async fn delete(pool: &PgPool, uuid: Uuid, today: NaiveDate) -> Result<u64, StoreError> {
    let mut tx = pool.begin().await?;
    cancel_lunches_after(&mut tx, Owner::Office, uuid, today).await?;
    let done = sqlx::query("UPDATE offices SET is_deleted = true WHERE uuid = $1")
        .bind(uuid)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(done.rows_affected())
}

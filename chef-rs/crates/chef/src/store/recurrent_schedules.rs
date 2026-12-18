//! `RecurrentSchedulesService.kt`: the rules the job of U-05 turns into lunches. No transaction,
//! no cascade; the job's own queries (`getIntervalDate`) are U-05's.

use chrono::NaiveDate;
use sqlx::PgPool;
use uuid::Uuid;

use super::StoreError;
use super::schedules::to_column;
use crate::domain::recurrent_schedule::RecurrentSchedule;
use crate::domain::requests::{NewRecurrentSchedule, UpdatedRecurrentSchedule};

/// The columns read, by name (all NOT NULL, V6).
#[derive(sqlx::FromRow)]
pub(super) struct RecurrentRow {
    uuid: Uuid,
    menu_uuid: Uuid,
    office_uuid: Uuid,
    repetition_days: i32,
    next_date: NaiveDate,
    is_deleted: bool,
}

impl From<RecurrentRow> for RecurrentSchedule {
    fn from(r: RecurrentRow) -> RecurrentSchedule {
        RecurrentSchedule {
            uuid: r.uuid,
            menu_uuid: r.menu_uuid,
            office_uuid: r.office_uuid,
            repetition_days: r.repetition_days,
            next_date: r.next_date,
            is_deleted: r.is_deleted,
        }
    }
}

/// `getAll` (`RecurrentSchedulesService.kt:24-29`): not deleted, **no `ORDER BY`** (the database's
/// order; masked `order-free` / `date-order-set`).
pub async fn get_all(pool: &PgPool) -> Result<Vec<RecurrentSchedule>, StoreError> {
    let rows: Vec<RecurrentRow> = sqlx::query_as(
        "SELECT uuid, menu_uuid, office_uuid, repetition_days, next_date, is_deleted FROM recurrent_schedules WHERE is_deleted = false",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(RecurrentSchedule::from).collect())
}

/// `getIntervalDate` (`RecurrentSchedulesService.kt:31-44`), the job's one read: not deleted,
/// `next_date` **strictly after** `from` and at most `to` (D-1-09: a rule due today or earlier is
/// never in it), **no `ORDER BY`**.
pub async fn get_interval_date(
    pool: &PgPool,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<RecurrentSchedule>, StoreError> {
    let rows: Vec<RecurrentRow> = sqlx::query_as(
        "SELECT uuid, menu_uuid, office_uuid, repetition_days, next_date, is_deleted FROM recurrent_schedules WHERE is_deleted = false AND next_date > $1 AND next_date <= $2",
    )
    .bind(from)
    .bind(to)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(RecurrentSchedule::from).collect())
}

/// `getByUuid` (`RecurrentSchedulesService.kt:46-51`): **no `is_deleted` filter** (R-1-15).
pub async fn get_by_uuid(
    pool: &PgPool,
    uuid: Uuid,
) -> Result<Option<RecurrentSchedule>, StoreError> {
    let row: Option<RecurrentRow> = sqlx::query_as(
        "SELECT uuid, menu_uuid, office_uuid, repetition_days, next_date, is_deleted FROM recurrent_schedules WHERE uuid = $1",
    )
    .bind(uuid)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(RecurrentSchedule::from))
}

/// `insert` (`RecurrentSchedulesService.kt:53-61`): the rows inserted (always 1).
pub async fn insert(
    pool: &PgPool,
    uuid: Uuid,
    new: &NewRecurrentSchedule,
) -> Result<u64, StoreError> {
    let next_date = to_column(new.next_date)?;
    let done = sqlx::query(
        "INSERT INTO recurrent_schedules (uuid, menu_uuid, office_uuid, repetition_days, next_date, is_deleted) VALUES ($1, $2, $3, $4, $5, false)",
    )
    .bind(uuid)
    .bind(new.menu_uuid)
    .bind(new.office_uuid)
    .bind(new.repetition_days)
    .bind(next_date)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// `update` (`RecurrentSchedulesService.kt:63-75`): the four columns, no `is_deleted` filter.
pub async fn update(
    pool: &PgPool,
    uuid: Uuid,
    updated: &UpdatedRecurrentSchedule,
) -> Result<u64, StoreError> {
    let next_date = to_column(updated.next_date)?;
    let done = sqlx::query(
        "UPDATE recurrent_schedules SET menu_uuid = $1, office_uuid = $2, repetition_days = $3, next_date = $4 WHERE uuid = $5",
    )
    .bind(updated.menu_uuid)
    .bind(updated.office_uuid)
    .bind(updated.repetition_days)
    .bind(next_date)
    .bind(uuid)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// `delete` (`RecurrentSchedulesService.kt:77-87`): only `is_deleted`, no transaction.
pub async fn delete(pool: &PgPool, uuid: Uuid) -> Result<u64, StoreError> {
    let done = sqlx::query("UPDATE recurrent_schedules SET is_deleted = true WHERE uuid = $1")
        .bind(uuid)
        .execute(pool)
        .await?;
    Ok(done.rows_affected())
}

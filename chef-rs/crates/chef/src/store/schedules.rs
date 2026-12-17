//! `SchedulesService.kt`, and the two calls `POST /schedules` makes after it
//! (`AttendancesService.insertAttendanceAllUsers`, `ExternalAttendancesService.insert`): one
//! function per legacy method. Only `delete` has a transaction; the three writes of a new lunch
//! are three separate calls on the pool (D-1-13: half-written data after a failure).

use chrono::NaiveDate;
use sqlx::PgPool;
use uuid::Uuid;

use super::StoreError;
use super::cascade::cancel_attendances_of;
use crate::domain::dates::JavaLocalDate;
use crate::domain::requests::{NewSchedule, UpdatedSchedule};
use crate::domain::schedule::Schedule;

/// The columns read, by name (all NOT NULL, V5).
#[derive(sqlx::FromRow)]
pub(super) struct ScheduleRow {
    uuid: Uuid,
    menu_uuid: Uuid,
    date: NaiveDate,
    office_uuid: Uuid,
    is_deleted: bool,
}

impl From<ScheduleRow> for Schedule {
    fn from(r: ScheduleRow) -> Schedule {
        Schedule {
            uuid: r.uuid,
            menu_uuid: r.menu_uuid,
            date: r.date,
            office_uuid: r.office_uuid,
            is_deleted: r.is_deleted,
        }
    }
}

/// A `java.time.LocalDate` as the database column: the legacy hands any `LocalDate` to JDBC, and a
/// year beyond what `chrono` holds is, here, the failure the insert or update would answer.
pub fn to_column(date: JavaLocalDate) -> Result<NaiveDate, StoreError> {
    date.to_naive()
        .ok_or_else(|| StoreError("the date is out of the database's range".into()))
}

/// `getAll` (`SchedulesService.kt:25-31`): not deleted, `ORDER BY date ASC`.
pub async fn get_all(pool: &PgPool) -> Result<Vec<Schedule>, StoreError> {
    let rows: Vec<ScheduleRow> = sqlx::query_as(
        "SELECT uuid, menu_uuid, date, office_uuid, is_deleted FROM schedules WHERE is_deleted = false ORDER BY date ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(Schedule::from).collect())
}

/// `getByUuid` (`SchedulesService.kt:33-38`): **no `is_deleted` filter** (R-1-15).
pub async fn get_by_uuid(pool: &PgPool, uuid: Uuid) -> Result<Option<Schedule>, StoreError> {
    let row: Option<ScheduleRow> = sqlx::query_as(
        "SELECT uuid, menu_uuid, date, office_uuid, is_deleted FROM schedules WHERE uuid = $1",
    )
    .bind(uuid)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(Schedule::from))
}

/// `insert` (`SchedulesService.kt:47-54`): the rows inserted (always 1), `is_deleted = false`.
pub async fn insert(pool: &PgPool, uuid: Uuid, new: &NewSchedule) -> Result<u64, StoreError> {
    let date = to_column(new.date)?;
    let done = sqlx::query(
        "INSERT INTO schedules (uuid, menu_uuid, date, office_uuid, is_deleted) VALUES ($1, $2, $3, $4, false)",
    )
    .bind(uuid)
    .bind(new.menu_uuid)
    .bind(date)
    .bind(new.office_uuid)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// `update` (`SchedulesService.kt:56-67`): the three columns, **no `is_deleted` filter**, nothing
/// else touched (no cascade: the attendances stay with the lunch whatever its new date).
pub async fn update(
    pool: &PgPool,
    uuid: Uuid,
    updated: &UpdatedSchedule,
) -> Result<u64, StoreError> {
    let date = to_column(updated.date)?;
    let done = sqlx::query(
        "UPDATE schedules SET menu_uuid = $1, date = $2, office_uuid = $3 WHERE uuid = $4",
    )
    .bind(updated.menu_uuid)
    .bind(date)
    .bind(updated.office_uuid)
    .bind(uuid)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// `delete` (`SchedulesService.kt:69-94`): one transaction, the lunch first, then **every**
/// attendance of it, then **every** guest row of it; the answer is the lunch's count.
pub async fn delete(pool: &PgPool, uuid: Uuid) -> Result<u64, StoreError> {
    let mut tx = pool.begin().await?;
    let done = sqlx::query("UPDATE schedules SET is_deleted = true WHERE uuid = $1")
        .bind(uuid)
        .execute(&mut *tx)
        .await?;
    cancel_attendances_of(&mut tx, &[uuid]).await?;
    tx.commit().await?;
    Ok(done.rows_affected())
}

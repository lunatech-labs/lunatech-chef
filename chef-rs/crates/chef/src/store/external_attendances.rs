//! `ExternalAttendancesService.kt`: the guest counts (`mig/V9`, `attendances_count SMALLINT`).

use sqlx::PgPool;
use uuid::Uuid;

use super::StoreError;

/// `insert` (`ExternalAttendancesService.kt:15-21`) of a new guest row: count 0, not deleted, a
/// random uuid. The rows inserted (always 1).
pub async fn insert(pool: &PgPool, schedule_uuid: Uuid) -> Result<u64, StoreError> {
    let done = sqlx::query(
        "INSERT INTO external_attendances (uuid, schedule_uuid, attendances_count, is_deleted) VALUES ($1, $2, 0, false)",
    )
    .bind(Uuid::new_v4())
    .bind(schedule_uuid)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// `update` (`ExternalAttendancesService.kt:23-32`): the count of a guest row, **no `is_deleted`
/// filter**. The legacy sends an `Int` to a `SMALLINT`: a value out of 16 bits is the database's
/// error (the cast below fails the same way), a negative one is accepted.
pub async fn update(pool: &PgPool, uuid: Uuid, count: i32) -> Result<u64, StoreError> {
    let done =
        sqlx::query("UPDATE external_attendances SET attendances_count = $1::int4 WHERE uuid = $2")
            .bind(count)
            .bind(uuid)
            .execute(pool)
            .await?;
    Ok(done.rows_affected())
}

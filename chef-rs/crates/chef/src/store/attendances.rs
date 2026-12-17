//! `AttendancesService.kt`: the attendance table (`mig/V8`). One function per legacy method, no
//! transaction (the legacy has none).

use sqlx::PgPool;
use uuid::Uuid;

use super::StoreError;
use super::users;
use crate::domain::attendance::Attendance;
use crate::domain::requests::NewAttendance;

/// The columns read, by name (`is_attending` is nullable, V8).
#[derive(sqlx::FromRow)]
pub(super) struct AttendanceRow {
    pub(super) uuid: Uuid,
    pub(super) schedule_uuid: Uuid,
    pub(super) user_uuid: Uuid,
    pub(super) is_attending: Option<bool>,
    pub(super) is_deleted: bool,
}

impl From<AttendanceRow> for Attendance {
    fn from(r: AttendanceRow) -> Attendance {
        Attendance {
            uuid: r.uuid,
            schedule_uuid: r.schedule_uuid,
            user_uuid: r.user_uuid,
            // `row[isAttending] ?: DEFAULT_FALSE` (`schemas/Attendances.kt:23`)
            is_attending: r.is_attending.unwrap_or(false),
            is_deleted: r.is_deleted,
        }
    }
}

/// `insert` (`AttendancesService.kt:22-30`): a **new** row (the caller's uuid, not deleted); there is
/// no unique key, so a second row for the same user and lunch is accepted. Rows inserted.
pub async fn insert(pool: &PgPool, uuid: Uuid, new: &NewAttendance) -> Result<u64, StoreError> {
    let done = sqlx::query(
        "INSERT INTO attendances (uuid, schedule_uuid, user_uuid, is_attending, is_deleted) VALUES ($1, $2, $3, $4, false)",
    )
    .bind(uuid)
    .bind(new.schedule_uuid)
    .bind(new.user_uuid)
    .bind(new.is_attending)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// `getByUuid` (`AttendancesService.kt:32-38`): **no `is_deleted` filter** (R-1-15).
pub async fn get_by_uuid(pool: &PgPool, uuid: Uuid) -> Result<Option<Attendance>, StoreError> {
    let row: Option<AttendanceRow> = sqlx::query_as(
        "SELECT uuid, schedule_uuid, user_uuid, is_attending, is_deleted FROM attendances WHERE uuid = $1",
    )
    .bind(uuid)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(Attendance::from))
}

/// `update` (`AttendancesService.kt:40-48`): only `is_attending`, **no `is_deleted` filter**.
pub async fn update(pool: &PgPool, uuid: Uuid, is_attending: bool) -> Result<u64, StoreError> {
    let done = sqlx::query("UPDATE attendances SET is_attending = $1 WHERE uuid = $2")
        .bind(is_attending)
        .bind(uuid)
        .execute(pool)
        .await?;
    Ok(done.rows_affected())
}

/// `insertAttendanceAllUsers` (`AttendancesService.kt:48-60`): one attendance per user of
/// `UsersService.getAll()` (not deleted, by name), **each its own statement** with a random uuid,
/// so a failure at user k leaves the k-1 rows before it (D-1-13). The sum of the rows inserted.
pub async fn insert_attendance_all_users(
    pool: &PgPool,
    schedule_uuid: Uuid,
    is_attending: Option<bool>,
) -> Result<u64, StoreError> {
    let mut total = 0;
    for user in users::get_all(pool).await? {
        let done = sqlx::query(
            "INSERT INTO attendances (uuid, schedule_uuid, user_uuid, is_attending, is_deleted) VALUES ($1, $2, $3, $4, false)",
        )
        .bind(Uuid::new_v4())
        .bind(schedule_uuid)
        .bind(user.uuid)
        .bind(is_attending)
        .execute(pool)
        .await?;
        total += done.rows_affected();
    }
    Ok(total)
}

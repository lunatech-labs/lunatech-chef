//! `AttendancesWithScheduleInfoService.kt`: a user's attendances with the lunch's menu (and
//! dishes), date and office city (read only).

use chrono::NaiveDate;
use sqlx::PgPool;
use uuid::Uuid;

use super::StoreError;
use super::attendances::AttendanceRow;
use super::schedules::to_column;
use super::{menus_with_dishes, offices, schedules};
use crate::domain::attendance::{Attendance, AttendanceWithInfo};
use crate::domain::dates::JavaLocalDate;

/// `getByUserUuidFiltered` (`AttendancesWithScheduleInfoService.kt:28-53`): the user's attendances
/// **not deleted**, whose lunch (a left join on `schedules`, **no filter on the lunch's own
/// `is_deleted`**) is on or after `from_date` and in `office` when given, `ORDER BY date DESC`
/// (ties: the database's order, masked `date-order-set`). Each is then read with its lunch, the
/// menu (`!!`) and the office **city**; a lunch without its office drops the row (the legacy's
/// `flatMap` over an empty list). Static SQL: a NULL parameter drops its condition.
pub async fn get_by_user_uuid_filtered(
    pool: &PgPool,
    user: Uuid,
    from_date: Option<JavaLocalDate>,
    office: Option<Uuid>,
) -> Result<Vec<AttendanceWithInfo>, StoreError> {
    let from: Option<NaiveDate> = from_date.map(to_column).transpose()?;
    let rows: Vec<AttendanceRow> = sqlx::query_as(
        "SELECT a.uuid, a.schedule_uuid, a.user_uuid, a.is_attending, a.is_deleted FROM attendances a LEFT JOIN schedules s ON s.uuid = a.schedule_uuid WHERE a.user_uuid = $1 AND a.is_deleted = false AND ($2::date IS NULL OR s.date >= $2::date) AND ($3::uuid IS NULL OR s.office_uuid = $3::uuid) ORDER BY s.date DESC",
    )
    .bind(user)
    .bind(from)
    .bind(office)
    .fetch_all(pool)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let attendance = Attendance::from(row);
        out.extend(with_info(pool, attendance).await?);
    }
    Ok(out)
}

/// `getAttendanceWithInfo` (`AttendancesWithScheduleInfoService.kt:55-74`): the lunch by uuid (no
/// filter), its menu, and the office: none when the office is missing (cannot happen here: the
/// key is `NOT NULL`, `MATCH FULL`).
async fn with_info(
    pool: &PgPool,
    attendance: Attendance,
) -> Result<Option<AttendanceWithInfo>, StoreError> {
    let Some(schedule) = schedules::get_by_uuid(pool, attendance.schedule_uuid).await? else {
        return Ok(None);
    };
    let menu = menus_with_dishes::get_by_uuid(pool, schedule.menu_uuid).await?;
    let Some(office) = offices::get_by_uuid(pool, schedule.office_uuid).await? else {
        return Ok(None);
    };
    let menu = menu.ok_or_else(|| StoreError("the menu of the lunch is missing".into()))?;
    Ok(Some(AttendanceWithInfo {
        uuid: attendance.uuid,
        user_uuid: attendance.user_uuid,
        schedule_uuid: schedule.uuid,
        menu,
        date: schedule.date,
        office: office.city,
        is_attending: attendance.is_attending,
    }))
}

//! `SchedulesWithAttendanceInfoService.kt`: lunches with who is joining (read only).

use chrono::NaiveDate;
use sqlx::PgPool;
use uuid::Uuid;

use super::StoreError;
use super::schedules::{ScheduleRow, to_column};
use super::{menus, offices};
use crate::domain::attendance::ScheduleWithAttendanceInfo;
use crate::domain::dates::JavaLocalDate;
use crate::domain::schedule::Schedule;
use crate::domain::user::User;

/// The five columns the legacy selects for an attendant (`getScheduleWithAttendanceInfo`): the
/// others of its `User` are the entity's defaults (no office, not opted out).
#[derive(sqlx::FromRow)]
struct AttendantRow {
    uuid: Uuid,
    name: String,
    email_address: String,
    is_inactive: bool,
    is_deleted: bool,
}

impl From<AttendantRow> for User {
    fn from(r: AttendantRow) -> User {
        User {
            uuid: r.uuid,
            name: r.name,
            email_address: r.email_address,
            office_uuid: None,
            opt_out_lunches: false,
            is_inactive: r.is_inactive,
            is_deleted: r.is_deleted,
        }
    }
}

/// `getFiltered` (`SchedulesWithAttendanceInfoService.kt:20-42`): lunches not deleted, `date >=
/// from_date` and `office` when given, `ORDER BY date DESC` (masked `date-order-set`). Static
/// SQL: a NULL parameter drops its condition.
pub async fn get_filtered(
    pool: &PgPool,
    from_date: Option<JavaLocalDate>,
    office: Option<Uuid>,
) -> Result<Vec<ScheduleWithAttendanceInfo>, StoreError> {
    let from: Option<NaiveDate> = from_date.map(to_column).transpose()?;
    let rows: Vec<ScheduleRow> = sqlx::query_as(
        "SELECT uuid, menu_uuid, date, office_uuid, is_deleted FROM schedules WHERE is_deleted = false AND ($1::date IS NULL OR date >= $1::date) AND ($2::uuid IS NULL OR office_uuid = $2::uuid) ORDER BY date DESC",
    )
    .bind(from)
    .bind(office)
    .fetch_all(pool)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(with_attendance_info(pool, row.into()).await?);
    }
    Ok(out)
}

/// `getScheduleWithAttendanceInfo` (`SchedulesWithAttendanceInfoService.kt:44-84`): the menu name
/// (`!!`, no deleted filter), the office **city or `""`**, and the attendants: users (**deleted
/// or not**) with an attendance on this lunch that is `is_attending = true` and not deleted,
/// `ORDER BY name`. A user with two such attendances is listed twice, as in the legacy's join.
async fn with_attendance_info(
    pool: &PgPool,
    schedule: Schedule,
) -> Result<ScheduleWithAttendanceInfo, StoreError> {
    let menu = menus::get_by_uuid(pool, schedule.menu_uuid)
        .await?
        .ok_or_else(|| StoreError("the menu of the lunch is missing".into()))?;
    let office = offices::get_by_uuid(pool, schedule.office_uuid).await?;
    let attendants: Vec<AttendantRow> = sqlx::query_as(
        "SELECT u.uuid, u.name, u.email_address, u.is_inactive, u.is_deleted FROM users u LEFT JOIN attendances a ON a.user_uuid = u.uuid WHERE a.schedule_uuid = $1 AND a.is_attending = true AND a.is_deleted = false ORDER BY u.name ASC",
    )
    .bind(schedule.uuid)
    .fetch_all(pool)
    .await?;
    Ok(ScheduleWithAttendanceInfo {
        uuid: schedule.uuid,
        menu_name: menu.name,
        attendants: attendants.into_iter().map(User::from).collect(),
        date: schedule.date,
        office: office.map_or_else(String::new, |o| o.city),
    })
}

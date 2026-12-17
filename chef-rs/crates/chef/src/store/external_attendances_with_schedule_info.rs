//! `ExternalAttendancesWithScheduleInfoService.kt`: guest counts with the lunch's menu (and
//! dishes), date and office city (read only).

use chrono::NaiveDate;
use sqlx::PgPool;
use uuid::Uuid;

use super::StoreError;
use super::schedules::to_column;
use super::{menus_with_dishes, offices, schedules};
use crate::domain::attendance::ExternalAttendanceWithInfo;
use crate::domain::dates::JavaLocalDate;

/// The columns read, by name (`attendances_count` is a `SMALLINT`, V9).
#[derive(sqlx::FromRow)]
struct ExternalRow {
    uuid: Uuid,
    schedule_uuid: Uuid,
    attendances_count: i16,
}

/// `getAllFromDateAndOffice` (`ExternalAttendancesWithScheduleInfoService.kt:28-50`): the guest
/// rows **not deleted**, whose lunch (a left join, **no filter on its `is_deleted`**) is on or
/// after `from_date` and in `office` when given, `ORDER BY date DESC` (masked `date-order-set`),
/// each with its lunch, menu (`!!`) and office city (a missing office drops the row).
pub async fn get_all_from_date_and_office(
    pool: &PgPool,
    from_date: Option<JavaLocalDate>,
    office: Option<Uuid>,
) -> Result<Vec<ExternalAttendanceWithInfo>, StoreError> {
    let from: Option<NaiveDate> = from_date.map(to_column).transpose()?;
    let rows: Vec<ExternalRow> = sqlx::query_as(
        "SELECT e.uuid, e.schedule_uuid, e.attendances_count FROM external_attendances e LEFT JOIN schedules s ON s.uuid = e.schedule_uuid WHERE e.is_deleted = false AND ($1::date IS NULL OR s.date >= $1::date) AND ($2::uuid IS NULL OR s.office_uuid = $2::uuid) ORDER BY s.date DESC",
    )
    .bind(from)
    .bind(office)
    .fetch_all(pool)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let Some(schedule) = schedules::get_by_uuid(pool, row.schedule_uuid).await? else {
            continue;
        };
        let menu = menus_with_dishes::get_by_uuid(pool, schedule.menu_uuid).await?;
        let Some(office) = offices::get_by_uuid(pool, schedule.office_uuid).await? else {
            continue;
        };
        let menu = menu.ok_or_else(|| StoreError("the menu of the lunch is missing".into()))?;
        out.push(ExternalAttendanceWithInfo {
            uuid: row.uuid,
            schedule_uuid: schedule.uuid,
            menu,
            date: schedule.date,
            office: office.city,
            attendances_count: i32::from(row.attendances_count),
        });
    }
    Ok(out)
}

//! `SchedulesWithMenuInfoService.kt`: lunches with their menu (and its dishes) and their office
//! (read only). The legacy reads the menu and the office one lunch at a time with `!!`: here a
//! missing one cannot exist (`NOT NULL`, `MATCH FULL` foreign keys, nothing is hard-deleted), and
//! would be answered as the 500 the `NullPointerException` is.

use chrono::NaiveDate;
use sqlx::PgPool;
use uuid::Uuid;

use super::StoreError;
use super::schedules::to_column;
use super::{menus_with_dishes, offices};
use crate::domain::dates::JavaLocalDate;
use crate::domain::schedule::{Schedule, ScheduleWithMenuInfo};

#[derive(sqlx::FromRow)]
struct ScheduleRow {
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

/// `getScheduleWithMenuInfo` (`SchedulesWithMenuInfoService.kt:81-98`): the menu **deleted or
/// not** (`getByUuid` has no filter), the office likewise.
async fn with_info(pool: &PgPool, s: Schedule) -> Result<ScheduleWithMenuInfo, StoreError> {
    let menu = menus_with_dishes::get_by_uuid(pool, s.menu_uuid)
        .await?
        .ok_or_else(|| StoreError("the menu of the lunch is missing".into()))?;
    let office = offices::get_by_uuid(pool, s.office_uuid)
        .await?
        .ok_or_else(|| StoreError("the office of the lunch is missing".into()))?;
    Ok(ScheduleWithMenuInfo {
        uuid: s.uuid,
        menu,
        date: s.date,
        office,
    })
}

/// `getFiltered` (`SchedulesWithMenuInfoService.kt:34-54`): not deleted, `date >= from` when given,
/// the office when given, `ORDER BY date DESC` (ties: the database's order, masked
/// `date-order-set`). Static SQL: a NULL parameter drops its condition.
pub async fn get_filtered(
    pool: &PgPool,
    from_date: Option<JavaLocalDate>,
    office: Option<Uuid>,
) -> Result<Vec<ScheduleWithMenuInfo>, StoreError> {
    let from = from_date.map(to_column).transpose()?;
    let rows: Vec<ScheduleRow> = sqlx::query_as(
        "SELECT uuid, menu_uuid, date, office_uuid, is_deleted FROM schedules WHERE is_deleted = false AND ($1::date IS NULL OR date >= $1::date) AND ($2::uuid IS NULL OR office_uuid = $2::uuid) ORDER BY date DESC",
    )
    .bind(from)
    .bind(office)
    .fetch_all(pool)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(with_info(pool, row.into()).await?);
    }
    Ok(out)
}

/// `getByUuid` (`SchedulesWithMenuInfoService.kt:56-79`): **no `is_deleted` filter** (R-1-15).
pub async fn get_by_uuid(
    pool: &PgPool,
    uuid: Uuid,
) -> Result<Option<ScheduleWithMenuInfo>, StoreError> {
    let row: Option<ScheduleRow> = sqlx::query_as(
        "SELECT uuid, menu_uuid, date, office_uuid, is_deleted FROM schedules WHERE uuid = $1",
    )
    .bind(uuid)
    .fetch_optional(pool)
    .await?;
    match row {
        None => Ok(None),
        Some(r) => Ok(Some(with_info(pool, r.into()).await?)),
    }
}

//! `RecurrentSchedulesWithMenuInfoService.kt`: rules with their menu (and dishes) and office
//! (read only), with the same `!!` reads as the lunches' view (see `schedules_with_menu_info`).

use sqlx::PgPool;
use uuid::Uuid;

use super::StoreError;
use super::recurrent_schedules::RecurrentRow;
use super::{menus_with_dishes, offices};
use crate::domain::recurrent_schedule::{RecurrentSchedule, RecurrentScheduleWithMenuInfo};

async fn with_info(
    pool: &PgPool,
    r: RecurrentSchedule,
) -> Result<RecurrentScheduleWithMenuInfo, StoreError> {
    let menu = menus_with_dishes::get_by_uuid(pool, r.menu_uuid)
        .await?
        .ok_or_else(|| StoreError("the menu of the rule is missing".into()))?;
    let office = offices::get_by_uuid(pool, r.office_uuid)
        .await?
        .ok_or_else(|| StoreError("the office of the rule is missing".into()))?;
    Ok(RecurrentScheduleWithMenuInfo {
        uuid: r.uuid,
        menu,
        next_date: r.next_date,
        office,
        repetition_days: r.repetition_days,
    })
}

/// `getFiltered` (`RecurrentSchedulesWithMenuInfoService.kt:29-44`): not deleted, the office when
/// given, **no `ORDER BY`**. Static SQL: a NULL parameter drops its condition.
pub async fn get_filtered(
    pool: &PgPool,
    office: Option<Uuid>,
) -> Result<Vec<RecurrentScheduleWithMenuInfo>, StoreError> {
    let rows: Vec<RecurrentRow> = sqlx::query_as(
        "SELECT uuid, menu_uuid, office_uuid, repetition_days, next_date, is_deleted FROM recurrent_schedules WHERE is_deleted = false AND ($1::uuid IS NULL OR office_uuid = $1::uuid)",
    )
    .bind(office)
    .fetch_all(pool)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(with_info(pool, row.into()).await?);
    }
    Ok(out)
}

/// `getByUuid` (`RecurrentSchedulesWithMenuInfoService.kt:46-69`): **no `is_deleted` filter**.
pub async fn get_by_uuid(
    pool: &PgPool,
    uuid: Uuid,
) -> Result<Option<RecurrentScheduleWithMenuInfo>, StoreError> {
    let row: Option<RecurrentRow> = sqlx::query_as(
        "SELECT uuid, menu_uuid, office_uuid, repetition_days, next_date, is_deleted FROM recurrent_schedules WHERE uuid = $1",
    )
    .bind(uuid)
    .fetch_optional(pool)
    .await?;
    match row {
        None => Ok(None),
        Some(r) => Ok(Some(with_info(pool, r.into()).await?)),
    }
}

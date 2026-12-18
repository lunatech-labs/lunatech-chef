//! The soft-delete cascade shared by offices and menus (R-1-13): deleting an office or a menu
//! cancels its lunches **strictly after** a date, with their attendances and guest counts
//! (`OfficesService.kt:60-106`, `MenusService.kt:117-163`: the same code, only the owner table and
//! the schedule column differ).
//!
//! Faithful to the legacy, the helper **never filters on `is_deleted`** (a lunch already deleted
//! after the date is selected again and its live attendances are cancelled), and it does not touch
//! the owner row: the caller updates that **after** it, in the same transaction, and returns that
//! count. The legacy loops lunch by lunch; the set-based statements below reach the same state.

use chrono::NaiveDate;
use sqlx::PgConnection;
use uuid::Uuid;

/// Whose lunches to cancel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Office,
    Menu,
}

/// Cancels the lunches of `owner` dated after `after`, with their attendances and external
/// attendances. Runs on the caller's transaction (`&mut *tx`); static SQL per owner.
pub async fn cancel_lunches_after(
    conn: &mut PgConnection,
    owner: Owner,
    uuid: Uuid,
    after: NaiveDate,
) -> Result<(), sqlx::Error> {
    let sql = match owner {
        Owner::Office => {
            "UPDATE schedules SET is_deleted = true WHERE office_uuid = $1 AND date > $2 RETURNING uuid"
        }
        Owner::Menu => {
            "UPDATE schedules SET is_deleted = true WHERE menu_uuid = $1 AND date > $2 RETURNING uuid"
        }
    };
    let lunches: Vec<(Uuid,)> = sqlx::query_as(sql)
        .bind(uuid)
        .bind(after)
        .fetch_all(&mut *conn)
        .await?;
    let ids: Vec<Uuid> = lunches.into_iter().map(|(id,)| id).collect();
    cancel_attendances_of(conn, &ids).await
}

/// The attendances and guest counts of these lunches, cancelled (the second half of the cascade,
/// also what `SchedulesService.delete` does for one lunch, `SchedulesService.kt:69-94`).
pub async fn cancel_attendances_of(
    conn: &mut PgConnection,
    lunches: &[Uuid],
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE attendances SET is_deleted = true WHERE schedule_uuid = ANY($1)")
        .bind(lunches)
        .execute(&mut *conn)
        .await?;
    sqlx::query("UPDATE external_attendances SET is_deleted = true WHERE schedule_uuid = ANY($1)")
        .bind(lunches)
        .execute(&mut *conn)
        .await?;
    Ok(())
}

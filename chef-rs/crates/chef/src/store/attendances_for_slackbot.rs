//! `AttendancesForSlackbotService.kt`: the unanswered attendances the reminder job asks about
//! (read only).

use chrono::NaiveDate;
use sqlx::PgPool;
use uuid::Uuid;

use super::StoreError;
use crate::domain::slack::AttendanceForSlackbot;

/// The columns read, by name; the left joins make all but the attendance's own uuid nullable.
#[derive(sqlx::FromRow)]
struct MissingRow {
    uuid: Uuid,
    email_address: Option<String>,
    date: Option<NaiveDate>,
    city: Option<String>,
    menu_name: Option<String>,
}

/// `getMissingAttendances` (`AttendancesForSlackbotService.kt:30-64`): the attendances whose answer
/// is **NULL** (`is_attending IS NULL`: "not answered", R-1-02), on a lunch dated from `from` to
/// `until` (both inclusive) that is not deleted, of a user who is not inactive, not deleted and
/// has not opted out. **No filter on the attendance's own `is_deleted`**, none on the menu or
/// the office being deleted (the menu name is read from `menus`: `MenuNames` is that table), and
/// no tie-break: `ORDER BY date ASC` only. The legacy's `DEFAULT_STRING` and `LocalDate.now()`
/// fallbacks are unreachable (the `WHERE` leaves no NULL date or user, the keys are NOT NULL).
pub async fn get_missing_attendances(
    pool: &PgPool,
    from: NaiveDate,
    until: NaiveDate,
) -> Result<Vec<AttendanceForSlackbot>, StoreError> {
    let rows: Vec<MissingRow> = sqlx::query_as(
        "SELECT a.uuid AS uuid, u.email_address AS email_address, s.date AS date, o.city AS city, m.name AS menu_name FROM attendances a LEFT JOIN schedules s ON s.uuid = a.schedule_uuid LEFT JOIN menus m ON s.menu_uuid = m.uuid LEFT JOIN users u ON a.user_uuid = u.uuid LEFT JOIN offices o ON s.office_uuid = o.uuid WHERE s.date >= $1 AND s.date <= $2 AND a.is_attending IS NULL AND s.is_deleted = false AND u.is_inactive = false AND u.is_deleted = false AND u.opt_out_lunches = false ORDER BY s.date ASC",
    )
    .bind(from)
    .bind(until)
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(AttendanceForSlackbot {
                attendance_uuid: row.uuid,
                email_address: row.email_address.unwrap_or_default(),
                date: row
                    .date
                    .ok_or_else(|| StoreError("a reminder row without a date".into()))?,
                office: row.city.unwrap_or_default(),
                menu_name: row.menu_name.unwrap_or_default(),
            })
        })
        .collect()
}

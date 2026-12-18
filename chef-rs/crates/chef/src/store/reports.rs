//! `ReportService.kt`: the rows of the monthly report (read only).

use chrono::NaiveDate;
use sqlx::PgPool;

use super::StoreError;
use crate::domain::report::AttendeeReportEntry;

/// `country` is selected and never read: `DISTINCT` and `ORDER BY` of the legacy use it.
/// The columns read, by name; every one but the date can be NULL through a left join.
#[derive(sqlx::FromRow)]
struct ReportRow {
    date: Option<NaiveDate>,
    name: Option<String>,
    city: Option<String>,
    attendances_count: Option<i16>,
}

/// `getListAttendeesByMonth` (`ReportService.kt:27-60`): the attendances **not deleted** with
/// `is_attending = true`, left-joined to their user, lunch, the lunch's guest rows and office,
/// whose lunch date is between `first` and `last` (both inclusive); `SELECT DISTINCT` on
/// (date, name, city, country, guest count) (D-1-07: two rows alike collapse) in the order of date,
/// name, city, country. **No filter on the user, lunch, office or guest row being deleted** (D-1-21
/// is only that a deleted user's attendances are deleted too, `UsersService.kt:107-115`), and none on
/// a lunch without a guest row (the count reads 0). A lunch where nobody said yes has no row (D-1-20).
pub async fn get_list_attendees_by_month(
    pool: &PgPool,
    first: NaiveDate,
    last: NaiveDate,
) -> Result<Vec<AttendeeReportEntry>, StoreError> {
    let rows: Vec<ReportRow> = sqlx::query_as(
        "SELECT DISTINCT s.date AS date, u.name AS name, o.city AS city, o.country AS country, e.attendances_count AS attendances_count FROM attendances a LEFT JOIN users u ON a.user_uuid = u.uuid LEFT JOIN schedules s ON a.schedule_uuid = s.uuid LEFT JOIN external_attendances e ON s.uuid = e.schedule_uuid LEFT JOIN offices o ON s.office_uuid = o.uuid WHERE s.date >= $1 AND s.date <= $2 AND a.is_deleted = false AND a.is_attending = true ORDER BY s.date ASC, u.name ASC, o.city ASC, o.country ASC",
    )
    .bind(first)
    .bind(last)
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(AttendeeReportEntry {
                // `row[Schedules.date] ?: LocalDate.now()`: the `WHERE` leaves no NULL date
                date: row
                    .date
                    .ok_or_else(|| StoreError("a report row without a date".into()))?,
                name: row.name.unwrap_or_default(),
                city: row.city.unwrap_or_default(),
                external_attendees: row.attendances_count.map_or(0, i32::from),
            })
        })
        .collect()
}

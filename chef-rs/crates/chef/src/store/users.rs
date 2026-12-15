//! `users` reads (`persistence/services/UsersService.kt`).

use sqlx::PgPool;
use uuid::Uuid;

use crate::domain::user::User;

type Row = (
    Option<Uuid>,
    Option<String>,
    Option<String>,
    Option<Uuid>,
    Option<bool>,
    Option<bool>,
    Option<bool>,
);

/// Ktorm `doCreateEntity` with `Utils.kt` defaults: a NULL column becomes the zero UUID, `""` or
/// `false`, except `office_uuid`, which the legacy type keeps nullable.
fn to_user(r: Row) -> User {
    User {
        uuid: r.0.unwrap_or(Uuid::nil()),
        name: r.1.unwrap_or_default(),
        email_address: r.2.unwrap_or_default(),
        office_uuid: r.3,
        opt_out_lunches: r.4.unwrap_or(false),
        is_inactive: r.5.unwrap_or(false),
        is_deleted: r.6.unwrap_or(false),
    }
}

/// `getByEmailAddress` (`UsersService.kt:52-59`): exact, case-sensitive match, **no `is_deleted`
/// filter** (D-1-17, a deleted user is still found). No cache (ADR-002 amendment 1).
pub async fn by_email(pool: &PgPool, email: &str) -> Result<Option<User>, sqlx::Error> {
    let row: Option<Row> = sqlx::query_as(
        "SELECT uuid, name, email_address, office_uuid, opt_out_lunches, is_inactive, is_deleted \
         FROM users WHERE email_address = $1",
    )
    .bind(email)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(to_user))
}

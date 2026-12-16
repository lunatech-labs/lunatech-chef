//! `users` reads (`persistence/services/UsersService.kt`).

use sqlx::PgPool;
use uuid::Uuid;

use super::StoreError;
use crate::domain::user::User;

/// The columns read, by name: a tuple of seven look-alike columns is a trap (named fields cannot
/// be swapped).
#[derive(sqlx::FromRow)]
struct UserRow {
    uuid: Option<Uuid>,
    name: Option<String>,
    email_address: Option<String>,
    office_uuid: Option<Uuid>,
    opt_out_lunches: Option<bool>,
    is_inactive: Option<bool>,
    is_deleted: Option<bool>,
}

/// Ktorm `doCreateEntity` with `Utils.kt` defaults: a NULL column becomes the zero UUID, `""` or
/// `false`, except `office_uuid`, which the legacy type keeps nullable.
impl From<UserRow> for User {
    fn from(r: UserRow) -> User {
        User {
            uuid: r.uuid.unwrap_or(Uuid::nil()),
            name: r.name.unwrap_or_default(),
            email_address: r.email_address.unwrap_or_default(),
            office_uuid: r.office_uuid,
            opt_out_lunches: r.opt_out_lunches.unwrap_or(false),
            is_inactive: r.is_inactive.unwrap_or(false),
            is_deleted: r.is_deleted.unwrap_or(false),
        }
    }
}

/// `getByEmailAddress` (`UsersService.kt:52-59`): exact, case-sensitive match, **no `is_deleted`
/// filter** (D-1-17, a deleted user is still found). No cache (ADR-002 amendment 1).
pub async fn by_email(pool: &PgPool, email: &str) -> Result<Option<User>, StoreError> {
    let row: Option<UserRow> = sqlx::query_as(
        "SELECT uuid, name, email_address, office_uuid, opt_out_lunches, is_inactive, is_deleted \
         FROM users WHERE email_address = $1",
    )
    .bind(email)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(User::from))
}

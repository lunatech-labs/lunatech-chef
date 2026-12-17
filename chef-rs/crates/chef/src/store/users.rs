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

use chrono::NaiveDate;

use crate::domain::requests::{NewUser, UpdatedUser};
use crate::domain::user::name_from_email;

/// `getAll` (`UsersService.kt:33-39`): not deleted, `ORDER BY name ASC` (the database's collation).
pub async fn get_all(pool: &PgPool) -> Result<Vec<User>, StoreError> {
    let rows: Vec<UserRow> = sqlx::query_as(
        "SELECT uuid, name, email_address, office_uuid, opt_out_lunches, is_inactive, is_deleted FROM users WHERE is_deleted = false ORDER BY name ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(User::from).collect())
}

/// `getByUuid` (`UsersService.kt:41-46`): **no `is_deleted` filter** (R-1-15).
pub async fn get_by_uuid(pool: &PgPool, uuid: Uuid) -> Result<Option<User>, StoreError> {
    let row: Option<UserRow> = sqlx::query_as(
        "SELECT uuid, name, email_address, office_uuid, opt_out_lunches, is_inactive, is_deleted FROM users WHERE uuid = $1",
    )
    .bind(uuid)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(User::from))
}

/// `insert` (`UsersService.kt:57-67`): the rows inserted. A second user with the same email breaks
/// the unique index of V11: a database error. No transaction.
pub async fn insert(pool: &PgPool, user: &User) -> Result<u64, StoreError> {
    let done = sqlx::query(
        "INSERT INTO users (uuid, name, email_address, office_uuid, opt_out_lunches, is_inactive, is_deleted) VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(user.uuid)
    .bind(&user.name)
    .bind(&user.email_address)
    .bind(user.office_uuid)
    .bind(user.opt_out_lunches)
    .bind(user.is_inactive)
    .bind(user.is_deleted)
    .execute(pool)
    .await?;
    Ok(done.rows_affected())
}

/// The user a `POST /users` makes (`User.fromNewUser`, with the uuid given).
pub fn user_from_new(uuid: Uuid, new: NewUser) -> User {
    User {
        uuid,
        name: new.name,
        email_address: new.email_address,
        office_uuid: new.office_uuid,
        opt_out_lunches: new.opt_out_lunches,
        is_inactive: false,
        is_deleted: false,
    }
}

/// `update` (`UsersService.kt:69-84`): the office and the opt-out set **both** (a request that
/// leaves the office out clears it), no `is_deleted` filter, no transaction; the rows updated.
pub async fn update(pool: &PgPool, uuid: Uuid, user: &UpdatedUser) -> Result<u64, StoreError> {
    let done =
        sqlx::query("UPDATE users SET office_uuid = $1, opt_out_lunches = $2 WHERE uuid = $3")
            .bind(user.office_uuid)
            .bind(user.opt_out_lunches)
            .bind(uuid)
            .execute(pool)
            .await?;
    Ok(done.rows_affected())
}

/// `delete` (`UsersService.kt:96-117`): one transaction, the user flagged, then **every** attendance
/// of the user (no date filter); the **user** rows updated (0 or 1).
pub async fn delete(pool: &PgPool, uuid: Uuid) -> Result<u64, StoreError> {
    let mut tx = pool.begin().await?;
    let done = sqlx::query("UPDATE users SET is_deleted = true WHERE uuid = $1")
        .bind(uuid)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE attendances SET is_deleted = true WHERE user_uuid = $1")
        .bind(uuid)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(done.rows_affected())
}

/// `provision` (`UsersService.kt:119-141`): the user by email (deleted ones included, D-1-17),
/// else create them and enrol them. **Any** failure of the creation (the unique index when two
/// first requests race, a value too long for its column, a database error) is followed by one
/// more lookup by email: a row found is answered (the loser of a race gets the winner's), none
/// found answers the original error. The failed transaction is already rolled back by then.
pub async fn provision(pool: &PgPool, email: &str, today: NaiveDate) -> Result<User, StoreError> {
    if let Some(user) = by_email(pool, email).await? {
        return Ok(user);
    }
    match insert_with_enrolment(pool, email, today).await {
        Ok(user) => Ok(user),
        Err(first) => match by_email(pool, email).await? {
            Some(user) => Ok(user),
            None => Err(first),
        },
    }
}

/// `insertWithEnrolment` (`UsersService.kt:143-163`): in one transaction the user (a random uuid,
/// the name built from the email, no office) and one "not answered" attendance for **every** lunch
/// dated `today` or later: in every office, and **cancelled lunches too** (D-1-10, no
/// `is_deleted` filter).
async fn insert_with_enrolment(
    pool: &PgPool,
    email: &str,
    today: NaiveDate,
) -> Result<User, StoreError> {
    let user = user_from_new(
        Uuid::new_v4(),
        NewUser {
            name: name_from_email(email),
            email_address: email.to_owned(),
            office_uuid: None,
            opt_out_lunches: false,
        },
    );
    let mut tx = pool.begin().await?;
    sqlx::query(
        "INSERT INTO users (uuid, name, email_address, office_uuid, opt_out_lunches, is_inactive, is_deleted) VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(user.uuid)
    .bind(&user.name)
    .bind(&user.email_address)
    .bind(user.office_uuid)
    .bind(user.opt_out_lunches)
    .bind(user.is_inactive)
    .bind(user.is_deleted)
    .execute(&mut *tx)
    .await?;
    let lunches: Vec<(Uuid,)> = sqlx::query_as("SELECT uuid FROM schedules WHERE date >= $1")
        .bind(today)
        .fetch_all(&mut *tx)
        .await?;
    for (lunch,) in lunches {
        sqlx::query(
            "INSERT INTO attendances (uuid, schedule_uuid, user_uuid, is_attending, is_deleted) VALUES ($1, $2, $3, NULL, false)",
        )
        .bind(Uuid::new_v4())
        .bind(lunch)
        .bind(user.uuid)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(user)
}

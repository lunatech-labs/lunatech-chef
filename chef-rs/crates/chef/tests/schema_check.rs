//! The V12 startup check (B-04 retired). Each test gets its own database (`#[sqlx::test]`), and
//! builds the Flyway history table by hand: DDL is allowed in tests only.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use chef::store::{check_schema, schema_version};
use sqlx::PgPool;

async fn history(pool: &PgPool, rows: &[(&str, bool)]) {
    sqlx::raw_sql(
        "CREATE TABLE flyway_schema_history (installed_rank INT PRIMARY KEY, version VARCHAR(50), success BOOLEAN NOT NULL)",
    )
    .execute(pool)
    .await
    .unwrap();
    for (i, (v, ok)) in rows.iter().enumerate() {
        sqlx::query("INSERT INTO flyway_schema_history (installed_rank, version, success) VALUES ($1, $2, $3)")
            .bind(i as i32 + 1)
            .bind(if v.is_empty() { None } else { Some(*v) })
            .bind(*ok)
            .execute(pool)
            .await
            .unwrap();
    }
}

fn range(to: u32) -> Vec<(String, bool)> {
    (1..=to).map(|v| (v.to_string(), true)).collect()
}

async fn check(pool: &PgPool, rows: Vec<(String, bool)>) -> bool {
    let rows: Vec<(&str, bool)> = rows.iter().map(|(v, ok)| (v.as_str(), *ok)).collect();
    history(pool, &rows).await;
    check_schema(pool).await.is_ok()
}

#[sqlx::test(migrations = false)]
async fn v12_starts(pool: PgPool) {
    // Rows 1..12: a text max() would answer "9" (the lexical trap).
    assert!(check(&pool, range(12)).await);
}

#[sqlx::test(migrations = false)]
async fn v11_is_refused(pool: PgPool) {
    assert!(!check(&pool, range(11)).await);
}

#[sqlx::test(migrations = false)]
async fn v13_is_refused(pool: PgPool) {
    assert!(!check(&pool, range(13)).await);
}

#[sqlx::test(migrations = false)]
async fn failed_v12_is_refused(pool: PgPool) {
    let mut rows = range(11);
    rows.push(("12".to_string(), false));
    assert!(!check(&pool, rows).await);
}

#[sqlx::test(migrations = false)]
async fn baseline_rows_without_version_are_ignored(pool: PgPool) {
    let mut rows = vec![(String::new(), true)];
    rows.extend(range(12));
    assert!(check(&pool, rows).await);
}

#[sqlx::test(migrations = false)]
async fn missing_history_table_is_an_error(pool: PgPool) {
    assert!(schema_version(&pool).await.is_err());
    assert!(check_schema(&pool).await.is_err());
}

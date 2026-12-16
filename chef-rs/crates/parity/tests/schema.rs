//! U-00b1c: the legacy schema fixture. Each test has its own database (`#[sqlx::test]`).

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use std::path::{Path, PathBuf};

use parity::schema::{apply_legacy_schema, legacy_migrations_dir};
use sqlx::PgPool;

async fn columns(pool: &PgPool, table: &str) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns WHERE table_name = $1 ORDER BY ordinal_position",
    )
    .bind(table)
    .fetch_all(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrations = false)]
async fn v1_to_v12_build_in_numeric_order(pool: PgPool) {
    apply_legacy_schema(&pool, &legacy_migrations_dir())
        .await
        .unwrap();
    let users = columns(&pool, "users").await;
    // V7 creates `users`, V10 adds a column to it and V12 drops one: a lexical order (V1, V10,
    // V11, V12, V2, ...) would fail before V7
    assert!(users.iter().any(|c| c == "opt_out_lunches"), "{users:?}");
    assert!(
        !users.iter().any(|c| c == "dietary_restrictions"),
        "{users:?}"
    );
    for table in [
        "offices",
        "dishes",
        "menus",
        "dishes_on_menus",
        "schedules",
        "attendances",
        "external_attendances",
    ] {
        assert!(
            !columns(&pool, table).await.is_empty(),
            "{table} is missing"
        );
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("parity-schema-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn copy_migrations(to: &Path) {
    for e in std::fs::read_dir(legacy_migrations_dir()).unwrap() {
        let p = e.unwrap().path();
        std::fs::copy(&p, to.join(p.file_name().unwrap())).unwrap();
    }
}

#[sqlx::test(migrations = false)]
async fn a_missing_folder_is_an_error_not_a_panic(pool: PgPool) {
    let e = apply_legacy_schema(&pool, &PathBuf::from("/nonexistent/migrations"))
        .await
        .unwrap_err();
    assert!(e.0.contains("/nonexistent/migrations"), "{e}");
}

#[sqlx::test(migrations = false)]
async fn a_wrong_number_of_files_is_an_error(pool: PgPool) {
    let dir = temp_dir("eleven");
    copy_migrations(&dir);
    std::fs::remove_file(dir.join("V12__drop_dietary_restrictions_from_users.sql")).unwrap();
    let e = apply_legacy_schema(&pool, &dir).await.unwrap_err();
    assert!(e.0.contains("found 11"), "{e}");
    // a file that is not a migration does not count
    let dir = temp_dir("twelve-and-a-note");
    copy_migrations(&dir);
    std::fs::write(dir.join("README.md"), "not a migration").unwrap();
    apply_legacy_schema(&pool, &dir).await.unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_file_that_fails_is_an_error_naming_it(pool: PgPool) {
    let dir = temp_dir("bad");
    copy_migrations(&dir);
    std::fs::write(
        dir.join("V12__drop_dietary_restrictions_from_users.sql"),
        "NOT SQL;",
    )
    .unwrap();
    let e = apply_legacy_schema(&pool, &dir).await.unwrap_err();
    assert!(e.0.contains("V12__drop_dietary"), "{e}");
}

//! The legacy schema, as Flyway builds it, for a test database (DDL is allowed in tests only).

use std::path::{Path, PathBuf};

use sqlx::PgPool;

/// The schema fixture could not be built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaError(pub String);

impl std::fmt::Display for SchemaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// The legacy migrations folder, from this crate's place in the repository.
pub fn legacy_migrations_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../src/main/resources/db/migration")
}

/// `V<n>__<name>.sql` files of `dir` in **numeric** version order (V1, V2, ..., V12; never
/// lexically).
fn migration_files(dir: &Path) -> Result<Vec<(u64, PathBuf)>, SchemaError> {
    let read =
        std::fs::read_dir(dir).map_err(|e| SchemaError(format!("{}: {e}", dir.display())))?;
    let mut files: Vec<(u64, PathBuf)> = Vec::new();
    for entry in read {
        let path = entry
            .map_err(|e| SchemaError(format!("{}: {e}", dir.display())))?
            .path();
        let version = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_prefix('V'))
            .and_then(|n| n.split("__").next())
            .and_then(|v| v.parse::<u64>().ok());
        if let Some(v) = version {
            files.push((v, path));
        }
    }
    files.sort();
    Ok(files)
}

/// Applies V1..V12 of `dir` to `pool`, each file as one multi-statement execute. A missing
/// folder, a number of files other than 12 and a file that fails are errors, never panics.
pub async fn apply_legacy_schema(pool: &PgPool, dir: &Path) -> Result<(), SchemaError> {
    let files = migration_files(dir)?;
    if files.len() != 12 {
        return Err(SchemaError(format!(
            "{}: expected V1..V12, found {} migration files",
            dir.display(),
            files.len()
        )));
    }
    for (_, file) in files {
        let sql = std::fs::read_to_string(&file)
            .map_err(|e| SchemaError(format!("{}: {e}", file.display())))?;
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(pool)
            .await
            .map_err(|e| SchemaError(format!("{}: {e}", file.display())))?;
    }
    Ok(())
}

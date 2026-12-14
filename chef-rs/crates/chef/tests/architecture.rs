//! Architecture rules of `.modernisation/context/02-build.md`, enforced by scanning the sources.
//! Written first in U-00a: every later unit must keep it green.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use std::fs;
use std::path::{Path, PathBuf};

fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.extend(rust_files(&path));
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    out
}

fn src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// Strips `//` comments so that documentation may name forbidden things.
fn code_of(path: &Path) -> String {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines()
        .map(|l| match l.find("//") {
            Some(i) => &l[..i],
            None => l,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn violations(layer: &str, forbidden: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    let dir = src().join(layer);
    for file in rust_files(&dir) {
        let code = code_of(&file);
        for needle in forbidden {
            if code.contains(needle) {
                found.push(format!("{}: uses `{}`", file.display(), needle));
            }
        }
    }
    found
}

const FRAMEWORK_CRATES: &[&str] = &[
    "axum::",
    "sqlx::",
    "reqwest::",
    "lettre::",
    "tokio::",
    "rust_xlsxwriter::",
    "tower_http::",
    "croner::",
];

#[test]
fn domain_is_pure() {
    let mut forbidden: Vec<&str> = FRAMEWORK_CRATES.to_vec();
    forbidden.extend([
        "crate::http",
        "crate::store",
        "crate::jobs",
        "crate::integrations",
    ]);
    let v = violations("domain", &forbidden);
    assert!(
        v.is_empty(),
        "domain must not depend on frameworks or outer layers:\n{}",
        v.join("\n")
    );
}

#[test]
fn store_depends_on_domain_only() {
    let v = violations(
        "store",
        &[
            "crate::http",
            "crate::jobs",
            "crate::integrations",
            "axum::",
            "reqwest::",
            "lettre::",
        ],
    );
    assert!(v.is_empty(), "store may only use domain:\n{}", v.join("\n"));
}

#[test]
fn integrations_depend_on_domain_only() {
    let v = violations(
        "integrations",
        &[
            "crate::http",
            "crate::jobs",
            "crate::store",
            "axum::",
            "sqlx::",
        ],
    );
    assert!(
        v.is_empty(),
        "integrations may only use domain:\n{}",
        v.join("\n")
    );
}

#[test]
fn http_has_no_sql_and_no_direct_integrations() {
    let v = violations("http", &["sqlx::", "crate::jobs", "crate::integrations"]);
    assert!(
        v.is_empty(),
        "http must reach the database through store and integrations through domain traits:\n{}",
        v.join("\n")
    );
}

#[test]
fn jobs_use_integrations_through_traits() {
    let v = violations(
        "jobs",
        &["crate::http", "crate::integrations", "axum::", "sqlx::"],
    );
    assert!(
        v.is_empty(),
        "jobs may use domain and store only:\n{}",
        v.join("\n")
    );
}

#[test]
fn config_is_a_leaf() {
    let mut found = Vec::new();
    let file = src().join("config.rs");
    let code = code_of(&file);
    for needle in [
        "crate::domain",
        "crate::http",
        "crate::store",
        "crate::jobs",
        "crate::integrations",
    ] {
        if code.contains(needle) {
            found.push(format!("config.rs uses `{needle}`"));
        }
    }
    assert!(
        found.is_empty(),
        "config must be a leaf:\n{}",
        found.join("\n")
    );
}

#[test]
fn no_ddl_outside_tests() {
    let ddl = [
        "create table",
        "alter table",
        "drop table",
        "create index",
        "drop index",
        "create schema",
        "drop schema",
        "truncate ",
    ];
    let mut found = Vec::new();
    for file in rust_files(&src()) {
        let code = code_of(&file).to_lowercase();
        for needle in ddl {
            if code.contains(needle) {
                found.push(format!("{}: contains `{}`", file.display(), needle));
            }
        }
    }
    assert!(
        found.is_empty(),
        "the service never migrates (ADR-002):\n{}",
        found.join("\n")
    );
}

#[test]
fn no_sql_in_time_functions() {
    // The only wall-clock read allowed is the default Clock implementation.
    let clock = src().join("domain").join("clock.rs");
    let mut found = Vec::new();
    for file in rust_files(&src()).into_iter().filter(|f| *f != clock) {
        let code = code_of(&file).to_lowercase();
        for needle in ["current_date", "now()"] {
            if code.contains(needle) {
                found.push(format!("{}: contains `{}`", file.display(), needle));
            }
        }
    }
    assert!(
        found.is_empty(),
        "\"today\" comes from the injected Clock, never from SQL or now() (ADR-002 amendment 1):\n{}",
        found.join("\n")
    );
}

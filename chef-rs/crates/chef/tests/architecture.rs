//! Architecture rules of `.modernisation/context/02-build.md`, enforced by scanning the sources.
//! Written first in U-00a: every later unit must keep it green.
//!
//! The scan works on identifiers, not substrings: comments and string literals are removed, then
//! the code is split into identifier tokens. A forbidden crate or layer name is caught however it
//! is reached: `use axum as web`, `crate::{http, store}`, `super::super::store`. A layer must not
//! use another layer's name as an identifier at all, which also keeps the code readable.
//! DDL is searched inside string literals, where SQL lives.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use std::fs;
use std::path::{Path, PathBuf};

fn src() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn rust_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(rust_files(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    out
}

fn prev_is_ident(b: &[char], i: usize) -> bool {
    i > 0 && (b[i - 1].is_alphanumeric() || b[i - 1] == '_')
}

/// Splits Rust source into (code without comments and literals, contents of string literals).
fn lex(text: &str) -> (String, Vec<String>) {
    let b: Vec<char> = text.chars().collect();
    let (mut code, mut strings) = (String::new(), Vec::new());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let next = b.get(i + 1).copied();
        if c == '/' && next == Some('/') {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            let mut depth = 0;
            while i < b.len() {
                if b[i] == '/' && b.get(i + 1) == Some(&'*') {
                    depth += 1;
                    i += 2;
                } else if b[i] == '*' && b.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            code.push(' ');
        } else if c == 'r' && (next == Some('"') || next == Some('#')) && !prev_is_ident(&b, i) {
            let mut j = i + 1;
            let mut hashes = 0;
            while j < b.len() && b[j] == '#' {
                hashes += 1;
                j += 1;
            }
            if j < b.len() && b[j] == '"' {
                j += 1;
                let start = j;
                while j < b.len()
                    && !(b[j] == '"' && (0..hashes).all(|k| b.get(j + 1 + k) == Some(&'#')))
                {
                    j += 1;
                }
                strings.push(b[start..j.min(b.len())].iter().collect());
                i = j + 1 + hashes;
                code.push(' ');
            } else {
                code.push(c);
                i += 1;
            }
        } else if c == '"' {
            let mut j = i + 1;
            let mut s = String::new();
            while j < b.len() && b[j] != '"' {
                if b[j] == '\\' {
                    j += 1;
                }
                if j < b.len() {
                    s.push(b[j]);
                }
                j += 1;
            }
            strings.push(s);
            i = j + 1;
            code.push(' ');
        } else if c == '\'' && next == Some('\\') {
            // escaped char literal '\n', '\'', '\"', '\u{..}': skip to the closing quote
            let mut j = i + 2;
            j += 1;
            while j < b.len() && b[j] != '\'' {
                j += 1;
            }
            i = j + 1;
            code.push(' ');
        } else if c == '\'' && next.is_some() && b.get(i + 2) == Some(&'\'') {
            i += 3; // char literal 'x'
            code.push(' ');
        } else {
            code.push(c);
            i += 1;
        }
    }
    (code, strings)
}

fn identifiers(code: &str) -> Vec<String> {
    code.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

/// Every identifier in `layer` (a directory, or `name.rs`) checked against `forbidden`.
fn assert_clean(layer: &str, forbidden: &[&str], why: &str) {
    let path = src().join(layer);
    assert!(
        path.exists(),
        "layer {layer} is missing: {}",
        path.display()
    );
    let files = if path.is_dir() {
        rust_files(&path)
    } else {
        vec![path]
    };
    assert!(!files.is_empty(), "layer {layer} has no source file");
    let mut found = Vec::new();
    for f in &files {
        let (code, _) = lex(&fs::read_to_string(f).unwrap());
        for id in identifiers(&code) {
            if forbidden.contains(&id.as_str()) {
                found.push(format!("{}: `{}`", f.display(), id));
            }
        }
    }
    found.dedup();
    assert!(found.is_empty(), "{why}:\n{}", found.join("\n"));
}

const FRAMEWORKS: [&str; 8] = [
    "axum",
    "sqlx",
    "reqwest",
    "lettre",
    "tokio",
    "rust_xlsxwriter",
    "tower_http",
    "croner",
];

#[test]
fn domain_is_pure() {
    let mut f: Vec<&str> = FRAMEWORKS.to_vec();
    f.extend(["http", "store", "jobs", "integrations"]);
    assert_clean(
        "domain",
        &f,
        "domain must not depend on frameworks or outer layers",
    );
}

#[test]
fn store_depends_on_domain_only() {
    assert_clean(
        "store",
        &[
            "http",
            "jobs",
            "integrations",
            "axum",
            "reqwest",
            "lettre",
            "tower_http",
        ],
        "store may only use domain",
    );
}

#[test]
fn integrations_depend_on_domain_only() {
    assert_clean(
        "integrations",
        &["http", "jobs", "store", "axum", "sqlx", "tower_http"],
        "integrations may only use domain",
    );
}

#[test]
fn http_has_no_sql_and_no_direct_integrations() {
    assert_clean(
        "http",
        &[
            "sqlx",
            "jobs",
            "integrations",
            "reqwest",
            "lettre",
            "rust_xlsxwriter",
            "croner",
        ],
        "http must reach the database through store and integrations through domain traits",
    );
}

#[test]
fn jobs_use_integrations_through_traits() {
    assert_clean(
        "jobs",
        &[
            "http",
            "integrations",
            "axum",
            "sqlx",
            "tower_http",
            "reqwest",
            "lettre",
            "rust_xlsxwriter",
        ],
        "jobs may use domain and store only (outside systems through domain traits)",
    );
}

#[test]
fn config_is_a_leaf() {
    assert_clean(
        "config.rs",
        &["domain", "http", "store", "jobs", "integrations"],
        "config must be a leaf",
    );
}

/// Only the known roots: `lib.rs`, `main.rs`, `config.rs` and the five layer folders.
#[test]
fn src_root_holds_only_known_entries() {
    let allowed = [
        "lib.rs",
        "main.rs",
        "config.rs",
        "domain",
        "http",
        "store",
        "integrations",
        "jobs",
    ];
    let mut extra = Vec::new();
    for entry in fs::read_dir(src()).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().to_string();
        if !allowed.contains(&name.as_str()) {
            extra.push(name);
        }
    }
    assert!(
        extra.is_empty(),
        "unknown entries at the root of src/ (put code in a layer): {extra:?}"
    );
}

/// No sqlx compile-time macros (02-build.md): any `query…!(` or `migrate!(`. `verify.sh` also builds
/// the binary without dev-dependencies, where these macros are not even enabled.
#[test]
fn no_sqlx_compile_time_macros() {
    let mut found = Vec::new();
    for f in rust_files(&src()) {
        let (code, _) = lex(&fs::read_to_string(&f).unwrap());
        let compact: String = code.split_whitespace().collect();
        for (i, _) in compact.match_indices("!(") {
            let ident: String = compact[..i]
                .chars()
                .rev()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            if ident.starts_with("query") || ident == "migrate" {
                found.push(format!("{}: `{}!`", f.display(), ident));
            }
        }
    }
    assert!(
        found.is_empty(),
        "runtime sqlx queries only:\n{}",
        found.join("\n")
    );
}

/// Nothing may pull code into the crate around the layer folders or rename a crate.
#[test]
fn no_module_tricks() {
    let mut found = Vec::new();
    for f in rust_files(&src()) {
        let (code, _) = lex(&fs::read_to_string(&f).unwrap());
        let compact: String = code.split_whitespace().collect::<Vec<_>>().join(" ");
        for trick in [
            "extern crate",
            "#[path",
            "include!(",
            "include_str!(",
            "include_bytes!(",
        ] {
            if compact.contains(trick) {
                found.push(format!("{}: `{}`", f.display(), trick));
            }
        }
    }
    // lib.rs may not re-export a framework crate under another name.
    let (lib, _) = lex(&fs::read_to_string(src().join("lib.rs")).unwrap());
    for line in lib.lines().filter(|l| l.contains("pub use")) {
        for fw in FRAMEWORKS {
            if identifiers(line).iter().any(|i| i == fw) {
                found.push(format!("lib.rs re-exports `{fw}`"));
            }
        }
    }
    assert!(
        found.is_empty(),
        "module tricks are not allowed:\n{}",
        found.join("\n")
    );
}

/// DDL inside string literals (where SQL lives), whitespace-normalised.
#[test]
fn no_ddl_outside_tests() {
    const VERBS: [&str; 3] = ["create", "alter", "drop"];
    const OBJECTS: [&str; 14] = [
        "table",
        "index",
        "unique",
        "type",
        "sequence",
        "database",
        "schema",
        "view",
        "function",
        "extension",
        "trigger",
        "materialized",
        "or",
        "temporary",
    ];
    let mut found = Vec::new();
    for f in rust_files(&src()) {
        let (_, strings) = lex(&fs::read_to_string(&f).unwrap());
        for s in strings {
            let words: Vec<String> = s
                .to_lowercase()
                .split_whitespace()
                .map(str::to_string)
                .collect();
            for w in words.windows(2) {
                if VERBS.contains(&w[0].as_str()) && OBJECTS.contains(&w[1].as_str()) {
                    found.push(format!("{}: `{} {}`", f.display(), w[0], w[1]));
                }
            }
            if words.iter().any(|w| w == "truncate") {
                found.push(format!("{}: `truncate`", f.display()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "the service never migrates (ADR-002):\n{}",
        found.join("\n")
    );
}

/// "Today" comes from the injected Clock: no time function in SQL, and no wall-clock call
/// outside the default Clock (`domain/clock.rs`).
#[test]
fn time_only_from_the_clock() {
    let clock = src().join("domain").join("clock.rs");
    let mut found = Vec::new();
    for f in rust_files(&src()) {
        let (code, strings) = lex(&fs::read_to_string(&f).unwrap());
        for s in &strings {
            let l = s.to_lowercase();
            let words = l.split_whitespace().collect::<Vec<_>>().join(" ");
            let sql_time = [
                "current_date",
                "current_timestamp",
                "current_time",
                "localtimestamp",
                "localtime",
                "now()",
                "clock_timestamp(",
                "statement_timestamp(",
                "transaction_timestamp(",
            ];
            if sql_time.iter().any(|t| words.contains(t)) {
                found.push(format!("{}: SQL time function", f.display()));
            }
        }
        if f != clock {
            for w in identifiers(&code).windows(2) {
                if (w[0] == "Utc" || w[0] == "Local" || w[0] == "SystemTime") && w[1] == "now" {
                    found.push(format!("{}: `{}::now`", f.display(), w[0]));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "\"today\" comes from the injected Clock (ADR-002 amendment 1):\n{}",
        found.join("\n")
    );
}

/// Random UUIDs are made where the legacy makes them: in a route (`Office.fromNewOffice`), in a
/// service (`AttendancesService`, `UsersService.insertWithEnrolment`) or in a job (`RSJob`). So
/// `http`, `store` and `jobs` may call `new_v4`; `domain` stays pure, and nothing else needs one.
#[test]
fn random_uuids_never_in_domain_integrations_or_config() {
    let mut found = Vec::new();
    for f in rust_files(&src()) {
        if ["http", "store", "jobs"]
            .iter()
            .any(|l| f.starts_with(src().join(l)))
        {
            continue;
        }
        let (code, _) = lex(&fs::read_to_string(&f).unwrap());
        if identifiers(&code).iter().any(|i| i == "new_v4") {
            found.push(f.display().to_string());
        }
    }
    assert!(
        found.is_empty(),
        "`new_v4` outside http, store and jobs:\n{}",
        found.join("\n")
    );
}

/// `http` and `jobs` see the database through `store` only, and never a `sqlx` error type: every
/// public store function answers `StoreError`. `mod.rs` (the pool and the schema check) and
/// `cascade.rs` (helpers that run inside a store function's transaction) are the two exceptions.
#[test]
fn store_functions_answer_store_error_not_sqlx_error() {
    let mut found = Vec::new();
    for f in rust_files(&src().join("store")) {
        let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name == "mod.rs" || name == "cascade.rs" {
            continue;
        }
        let (code, _) = lex(&fs::read_to_string(&f).unwrap());
        if identifiers(&code)
            .windows(2)
            .any(|w| w[0] == "sqlx" && w[1] == "Error")
        {
            found.push(f.display().to_string());
        }
    }
    assert!(
        found.is_empty(),
        "`sqlx::Error` in a store module:\n{}",
        found.join("\n")
    );
}

/// SQL is a static string: no `format!` or `concat!` in the store modules (a built query is an injection
/// surface and an unreviewable one).
#[test]
fn store_sql_is_static() {
    let mut found = Vec::new();
    for f in rust_files(&src().join("store")) {
        if f.file_name().and_then(|n| n.to_str()) == Some("mod.rs") {
            continue; // the pool settings and the schema-version message, no query
        }
        let (code, _) = lex(&fs::read_to_string(&f).unwrap());
        let ids = identifiers(&code);
        if ids.iter().any(|i| i == "format" || i == "concat") {
            found.push(f.display().to_string());
        }
    }
    assert!(
        found.is_empty(),
        "`format!`/`concat!` in store:\n{}",
        found.join("\n")
    );
}

/// A transaction is the legacy's choice, not a safety net: where the legacy has none, a copy must
/// not add one (a rollback is a change of behaviour). Only the store modules on this list have a
/// transaction; a unit adds its file here, by name, in the same commit as its transaction, so the
/// addition is visible in review.
const STORE_MODULES_WITH_A_TRANSACTION: [&str; 4] =
    ["menus.rs", "offices.rs", "schedules.rs", "users.rs"];

#[test]
fn only_listed_store_modules_open_a_transaction() {
    let mut found = Vec::new();
    for f in rust_files(&src().join("store")) {
        let name = f
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_owned();
        if name == "mod.rs" || STORE_MODULES_WITH_A_TRANSACTION.contains(&name.as_str()) {
            continue;
        }
        let (code, _) = lex(&fs::read_to_string(&f).unwrap());
        if identifiers(&code)
            .iter()
            .any(|i| i == "begin" || i == "transaction")
        {
            found.push(f.display().to_string());
        }
    }
    assert!(
        found.is_empty(),
        "a transaction where the legacy has none:\n{}",
        found.join("\n")
    );
}

/// `http` reaches the database through `store` functions only: no pool method of its own.
#[test]
fn http_calls_no_pool_method() {
    assert_clean(
        "http",
        &[
            "begin",
            "acquire",
            "execute",
            "fetch_all",
            "fetch_one",
            "fetch_optional",
        ],
        "http must call store functions, not the pool",
    );
}

/// `jobs` reaches the database through `store` functions only, as `http` does: the `store::Pool`
/// alias lets a job name the pool, not use it.
#[test]
fn jobs_call_no_pool_method() {
    assert_clean(
        "jobs",
        &[
            "begin",
            "acquire",
            "execute",
            "fetch_all",
            "fetch_one",
            "fetch_optional",
        ],
        "jobs must call store functions, not the pool",
    );
}

/// The scanner itself must catch the bypasses a substring match missed.
#[test]
fn scanner_catches_known_bypasses() {
    let src = "use crate::{http, store};\nuse super::super::store as s;\nuse axum as web; // tokio\nconst Q: &str = \"CREATE  UNIQUE INDEX x\";\nlet u = \"http://x // y\";";
    let (code, strings) = lex(src);
    let ids = identifiers(&code);
    for needle in ["http", "store", "axum"] {
        assert!(ids.iter().any(|i| i == needle), "{needle}");
    }
    assert!(!ids.iter().any(|i| i == "tokio"), "comments are ignored");
    assert!(strings.iter().any(|s| s == "CREATE  UNIQUE INDEX x"));
    assert!(
        strings.iter().any(|s| s == "http://x // y"),
        "// inside a string is not a comment"
    );
}

/// A write by a read path: `Principal` only reads the user; the first login (`provision`) is made
/// by the handler of `GET /me` and nowhere else in `http`.
#[test]
fn provisioning_is_called_only_by_the_me_route() {
    let mut found = Vec::new();
    for f in rust_files(&src().join("http")) {
        if f.file_name().and_then(|n| n.to_str()) == Some("me.rs") {
            continue;
        }
        let (code, _) = lex(&fs::read_to_string(&f).unwrap());
        if identifiers(&code).iter().any(|i| i == "provision") {
            found.push(f.display().to_string());
        }
    }
    assert!(
        found.is_empty(),
        "`provision` outside http/me.rs:\n{}",
        found.join("\n")
    );
}

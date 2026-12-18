//! `domain::user::name_from_email` against the legacy function itself: `jvm-oracle-names.json`
//! holds what `UsersServiceKt.getUserNameFromEmail` answered on JDK 25 (`oracle-names.jsh`).

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use chef::domain::user::name_from_email;
use serde_json::Value;

#[test]
fn every_answer_of_the_legacy_function_is_reproduced() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/jvm/jvm-oracle-names.json"
    );
    let cases: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert!(cases.len() >= 70, "the oracle has {} cases", cases.len());
    for c in &cases {
        let email = c["email"].as_str().unwrap();
        let want = c["name"]
            .as_str()
            .unwrap_or_else(|| panic!("{email}: the legacy threw"));
        assert_eq!(name_from_email(email), want, "{email:?}");
    }
}

#[test]
fn the_cases_that_a_plain_uppercase_gets_wrong() {
    // `ß` (Ss, not SS), ligatures, the dz digraphs, Greek with iota subscript, Georgian, and a
    // supplementary letter: each differs from `char::to_uppercase` (the oracle file has them all)
    assert_eq!(name_from_email("ßx@x.y"), "Ssx");
    assert_eq!(name_from_email("\u{fb01}nn@x.y"), "Finn");
    assert_eq!(name_from_email("\u{1c6}a@x.y"), "\u{1c5}a");
    assert_eq!(name_from_email("\u{1fb3}a@x.y"), "\u{391}\u{3b9}a");
    assert_eq!(name_from_email("\u{10d0}\u{10d1}@x.y"), "\u{10d0}\u{10d1}");
    assert_eq!(name_from_email("\u{10428}a@x.y"), "\u{10428}a");
    // the golden emails, and the parts the legacy keeps even when empty
    assert_eq!(name_from_email("normal.user@lunatech.nl"), "Normal User");
    assert_eq!(name_from_email("a..b@x.y"), "A  B");
    assert_eq!(name_from_email("@lunatech.nl"), "");
    assert_eq!(name_from_email("a@b@c"), "A");
}

/// Every scalar value: `HEX FIRST-FOUR-CODE-POINTS-OF-THE-NAME`, one per line, as
/// `oracle-names-sweep.jsh` writes it for the legacy. Run with
/// `NAMES_DUMP=/tmp/rust.txt cargo test -p chef --test user_names -- --ignored` and diff.
#[test]
#[ignore = "a tool: compares the whole Unicode range with the JVM when the toolchain or JDK changes"]
fn dump_every_scalar() {
    let Ok(path) = std::env::var("NAMES_DUMP") else {
        return;
    };
    let mut out = String::new();
    for cp in 0..=0x10FFFFu32 {
        let Some(c) = char::from_u32(cp) else {
            continue;
        };
        let name = name_from_email(&format!("{c}a.b@x.y"));
        let first: Vec<String> = name
            .chars()
            .take(4)
            .map(|x| format!("{:x}", x as u32))
            .collect();
        out.push_str(&format!("{cp:x} {}\n", first.join(",")));
    }
    std::fs::write(path, out).unwrap();
}

/// The Unicode tables of the Rust toolchain and of the JDK that produced the oracle. A toolchain
/// bump that changes the version must re-run the sweep above (a newly cased letter would be
/// titlecased here and left alone by the JVM, or the reverse).
#[test]
fn the_toolchains_unicode_version_is_the_one_the_sweep_was_checked_with() {
    // checked: JDK 25.0.5.1 (Unicode 16) against rustc 1.100.1 (Unicode 18), 2026-12-17
    assert_eq!(
        char::UNICODE_VERSION,
        (18, 0, 0),
        "re-run the sweep of oracle-names-sweep.jsh"
    );
}

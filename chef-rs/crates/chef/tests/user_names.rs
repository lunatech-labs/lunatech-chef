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

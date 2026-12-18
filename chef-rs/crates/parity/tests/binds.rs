//! U-00b1a: the bind rules of the manifest on hand-made responses, one test per rule shape.
//! The rules are the manifest's own, picked by label.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use chrono::NaiveDate;
use parity::labels::{Labels, Unbound};
use parity::manifest::{Bind, BindError, Manifest};
use parity::scenario::Scenario;
use parity::{golden_dir, manifest_path};
use serde_json::json;

const U1: &str = "11111111-1111-4111-8111-111111111111";
const U2: &str = "22222222-2222-4222-8222-222222222222";
const U3: &str = "33333333-3333-4333-8333-333333333333";
const U4: &str = "44444444-4444-4444-8444-444444444444";

fn rule(label: &str) -> Bind {
    Manifest::load(&manifest_path())
        .unwrap()
        .binds
        .into_iter()
        .find(|b| match b {
            Bind::Response { label: l, .. } | Bind::Find { label: l, .. } => l == label,
            Bind::Rows { label: l, .. } => l == label,
        })
        .unwrap_or_else(|| panic!("no rule for {label}"))
}

fn labels() -> Labels {
    Labels::new(NaiveDate::from_ymd_opt(2026, 12, 14).unwrap(), 4)
}

#[test]
fn find_by_a_plain_field() {
    let mut l = labels();
    let rows = json!([{"uuid": U1, "city": "Amsterdam"}, {"uuid": U2, "city": "Rotterdam"}]);
    assert_eq!(rule("office:Rotterdam").learn(&rows, &mut l), Ok(1));
    assert_eq!(l.uuid_of("office:Rotterdam"), Some(U2));
    assert_eq!(
        l.uuid_of("office:Amsterdam"),
        None,
        "only the rule's own label"
    );
}

#[test]
fn find_by_labelled_fields_and_a_date_array() {
    let mut l = labels();
    l.bind(U1, "office:Rotterdam");
    l.bind(U2, "menu:Menu A");
    let rows = json!([
        {"uuid": U3, "officeUuid": U1, "menuUuid": U2, "date": [2026, 12, 16]},
        {"uuid": U4, "officeUuid": U1, "menuUuid": U2, "date": [2026, 12, 15]},
    ]);
    // S1 is Rotterdam, Menu A, D+1 (2026-12-15)
    assert_eq!(rule("schedule:S1").learn(&rows, &mut l), Ok(1));
    assert_eq!(l.uuid_of("schedule:S1"), Some(U4));
    // and the date can be an ISO text too
    let mixed = "AbCdEf01-2345-4678-8abc-DEF012345678";
    let mut l2 = labels();
    l2.bind(mixed, "office:Rotterdam");
    l2.bind(U2, "menu:Menu A");
    let rows = json!([{"uuid": U3, "officeUuid": mixed, "menuUuid": U2, "date": "2026-12-15"}]);
    assert_eq!(
        rule("schedule:S1").learn(&rows, &mut l2),
        Ok(1),
        "UUIDs match without case"
    );
}

#[test]
fn the_first_matching_row_wins() {
    let mut l = labels();
    let rows = json!([{"uuid": U1, "name": "Bread"}, {"uuid": U2, "name": "Bread"}]);
    assert_eq!(rule("dish:Bread").learn(&rows, &mut l), Ok(1));
    assert_eq!(l.uuid_of("dish:Bread"), Some(U1));
}

#[test]
fn a_required_rule_with_no_row_fails_and_an_optional_one_does_not() {
    let mut l = labels();
    let rows = json!([{"uuid": U1, "name": "Soup"}]);
    assert_eq!(
        rule("dish:Bread").learn(&rows, &mut l),
        Err(BindError::NoRow("dish:Bread".into()))
    );
    // R3 may not exist (capture.py: `if "R3" in RS`)
    let recs = json!([{"uuid": U1, "nextDate": [2026, 12, 18]}]);
    assert_eq!(rule("recurrent:R3").learn(&recs, &mut l), Ok(0));
    assert_eq!(l.uuid_of("recurrent:R3"), None);
}

#[test]
fn a_rule_needing_an_unbound_label_says_which() {
    let mut l = labels();
    let rows = json!([{"uuid": U1, "officeUuid": U2, "menuUuid": U3, "date": [2026, 12, 15]}]);
    l.bind(U2, "office:Rotterdam");
    assert_eq!(
        rule("schedule:S1").learn(&rows, &mut l),
        Err(BindError::Unbound(Unbound("menu:Menu A".into()))),
        "the office is bound, so the missing menu is the one named"
    );
}

#[test]
fn scanning_rows_hands_out_no_new_label() {
    let mut l = labels();
    let rows = json!([
        {"uuid": U3, "city": "Paris"}, {"uuid": U4, "city": "Rome"}, {"uuid": U1, "city": "Rotterdam"}
    ]);
    rule("office:Rotterdam").learn(&rows, &mut l).unwrap();
    // U3 and U4 were looked at, not normalised: the next unknown UUID is still new-5
    assert_eq!(l.text(U3), "{{new-5}}");
}

#[test]
fn rows_are_labelled_from_the_label_of_their_schedule() {
    let mut l = labels();
    l.bind(U1, "schedule:S1");
    l.bind(U2, "schedule:S3");
    let rows = json!([
        {"uuid": U3, "scheduleUuid": U1},
        {"uuid": U4, "scheduleUuid": U2},
        {"uuid": "55555555-5555-4555-8555-555555555555", "scheduleUuid": "66666666-6666-4666-8666-666666666666"},
    ]);
    let normal = Bind::Rows {
        after_step: 49,
        actor: "admin".into(),
        path: "/attendancesWithScheduleInfo/{{user:normal}}".into(),
        key_field: "scheduleUuid".into(),
        label: "attendance:normal:{suffix}".into(),
    };
    assert_eq!(normal.learn(&rows, &mut l), Ok(3));
    assert_eq!(l.uuid_of("attendance:normal:S1"), Some(U3));
    assert_eq!(l.uuid_of("attendance:normal:S3"), Some(U4));
    assert_eq!(
        l.uuid_of("attendance:normal:?"),
        Some("55555555-5555-4555-8555-555555555555"),
        "an unknown schedule is `?`, as in the capture"
    );
    // the manifest's own rules have the same shape
    for who in ["normal", "admin"] {
        assert!(matches!(
            rule(&format!("attendance:{who}:{{suffix}}")),
            Bind::Rows { ref key_field, .. } if key_field == "scheduleUuid"
        ));
    }
    assert!(matches!(rule("external:{suffix}"), Bind::Rows { .. }));
}

#[test]
fn a_response_label_comes_from_the_step_itself() {
    let mut l = labels();
    let me = json!({"uuid": U1, "name": "Normal User"});
    assert_eq!(rule("user:normal").from_response(&me, &mut l), Ok(1));
    assert_eq!(l.uuid_of("user:normal"), Some(U1));
    assert_eq!(
        rule("user:admin").from_response(&json!({"name": "x"}), &mut l),
        Err(BindError::NoUuid("user:admin".into()))
    );
}

#[test]
fn every_rule_has_the_shape_the_capture_used() {
    let m = Manifest::load(&manifest_path()).unwrap();
    let find = m
        .binds
        .iter()
        .filter(|b| matches!(b, Bind::Find { .. }))
        .count();
    let rows = m
        .binds
        .iter()
        .filter(|b| matches!(b, Bind::Rows { .. }))
        .count();
    let response = m
        .binds
        .iter()
        .filter(|b| matches!(b, Bind::Response { .. }))
        .count();
    assert_eq!((response, find, rows), (2, 20, 3));
    // every learn query is asked as the admin, whoever the rows are about (capture.py:409)
    for b in &m.binds {
        if let Bind::Find { actor, .. } | Bind::Rows { actor, .. } = b {
            assert_eq!(actor, "admin");
        }
    }
    // the second `/menus` and `/schedules` queries (after steps 95 and 98) are there
    let after = |path: &str| -> Vec<u32> {
        let mut v: Vec<u32> = m
            .binds
            .iter()
            .filter_map(|b| match b {
                Bind::Find {
                    path: p,
                    after_step,
                    ..
                } if p == path => Some(*after_step),
                _ => None,
            })
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    };
    assert_eq!(after("/menus"), [29, 95]);
    assert_eq!(after("/schedules"), [41, 98]);
}

#[test]
fn a_matching_row_without_a_uuid_is_an_error_not_an_empty_binding() {
    let mut l = labels();
    for rows in [
        json!([{"city": "Rotterdam"}]),
        json!([{"uuid": 5, "city": "Rotterdam"}]),
    ] {
        assert_eq!(
            rule("office:Rotterdam").learn(&rows, &mut l),
            Err(BindError::NoUuid("office:Rotterdam".into()))
        );
    }
    assert_eq!(l.uuid_of("office:Rotterdam"), None);
}

#[test]
fn an_empty_uuid_is_never_bound() {
    let mut l = labels();
    l.bind("", "office:Nowhere");
    assert_eq!(l.uuid_of("office:Nowhere"), None);
    assert_eq!(l.label_of(""), None);
}

#[test]
fn a_find_compares_plain_text_exactly() {
    let mut l = labels();
    // "bread" is not "Bread": the capture compared with ==
    let rows = json!([{"uuid": U1, "name": "bread"}, {"uuid": U2, "name": "Bread "}]);
    assert_eq!(
        rule("dish:Bread").learn(&rows, &mut l),
        Err(BindError::NoRow("dish:Bread".into()))
    );
}

/// One row of the table of what the capture asked, and the recorded case it follows.
struct Pin {
    kind: &'static str,
    label: &'static str,
    path: &'static str,
    conds: &'static [(&'static str, &'static str)],
    after_step: u32,
    after_case: &'static str,
    optional: bool,
}

const fn pin(
    kind: &'static str,
    label: &'static str,
    path: &'static str,
    conds: &'static [(&'static str, &'static str)],
    after_step: u32,
    after_case: &'static str,
    optional: bool,
) -> Pin {
    Pin {
        kind,
        label,
        path,
        conds,
        after_step,
        after_case,
        optional,
    }
}

const RTM: &str = "{{office:Rotterdam}}";
const AMS: &str = "{{office:Amsterdam}}";

/// The 25 `L.add` points of `capture.py:300-505`, written out one by one, with the recorded case
/// each follows: `after_step` is the step of that case (`capture.py:344,359,371,388,409,431,485,489,501`).
const PINNED: [Pin; 25] = [
    pin(
        "response",
        "user:normal",
        "",
        &[],
        3,
        "me-normal-first-login",
        false,
    ),
    pin(
        "response",
        "user:admin",
        "",
        &[],
        4,
        "me-admin-first-login",
        false,
    ),
    pin(
        "find",
        "office:Rotterdam",
        "/offices",
        &[("city", "Rotterdam")],
        15,
        "post-office-invalid-body",
        false,
    ),
    pin(
        "find",
        "office:Amsterdam",
        "/offices",
        &[("city", "Amsterdam")],
        15,
        "post-office-invalid-body",
        false,
    ),
    pin(
        "find",
        "dish:Tomato soup",
        "/dishes",
        &[("name", "Tomato soup")],
        23,
        "post-dish-fish",
        false,
    ),
    pin(
        "find",
        "dish:Bread",
        "/dishes",
        &[("name", "Bread")],
        23,
        "post-dish-fish",
        false,
    ),
    pin(
        "find",
        "dish:Fish",
        "/dishes",
        &[("name", "Fish")],
        23,
        "post-dish-fish",
        false,
    ),
    pin(
        "find",
        "menu:Menu A",
        "/menus",
        &[("name", "Menu A")],
        29,
        "post-menu-empty",
        false,
    ),
    pin(
        "find",
        "menu:Menu B",
        "/menus",
        &[("name", "Menu B")],
        29,
        "post-menu-empty",
        false,
    ),
    pin(
        "find",
        "menu:Menu Empty",
        "/menus",
        &[("name", "Menu Empty")],
        29,
        "post-menu-empty",
        false,
    ),
    pin(
        "find",
        "schedule:S1",
        "/schedules",
        &[
            ("officeUuid", RTM),
            ("menuUuid", "{{menu:Menu A}}"),
            ("date", "D+1"),
        ],
        41,
        "post-schedule-S5",
        false,
    ),
    pin(
        "find",
        "schedule:S2",
        "/schedules",
        &[
            ("officeUuid", RTM),
            ("menuUuid", "{{menu:Menu B}}"),
            ("date", "D+1"),
        ],
        41,
        "post-schedule-S5",
        false,
    ),
    pin(
        "find",
        "schedule:S3",
        "/schedules",
        &[
            ("officeUuid", AMS),
            ("menuUuid", "{{menu:Menu A}}"),
            ("date", "D+2"),
        ],
        41,
        "post-schedule-S5",
        false,
    ),
    pin(
        "find",
        "schedule:S4",
        "/schedules",
        &[
            ("officeUuid", RTM),
            ("menuUuid", "{{menu:Menu A}}"),
            ("date", "D-34"),
        ],
        41,
        "post-schedule-S5",
        false,
    ),
    pin(
        "find",
        "schedule:S5",
        "/schedules",
        &[
            ("officeUuid", RTM),
            ("menuUuid", "{{menu:Menu B}}"),
            ("date", "D+9"),
        ],
        41,
        "post-schedule-S5",
        false,
    ),
    pin(
        "rows",
        "attendance:normal:{suffix}",
        "/attendancesWithScheduleInfo/{{user:normal}}",
        &[],
        49,
        "bad-fromdate",
        false,
    ),
    pin(
        "rows",
        "attendance:admin:{suffix}",
        "/attendancesWithScheduleInfo/{{user:admin}}",
        &[],
        49,
        "bad-fromdate",
        false,
    ),
    pin(
        "rows",
        "external:{suffix}",
        "/externalAttendancesWithScheduleInfo",
        &[],
        62,
        "post-attendance-for-other-forbidden",
        false,
    ),
    pin(
        "find",
        "menu:Menu C",
        "/menus",
        &[("name", "Menu C")],
        95,
        "post-menu-c",
        false,
    ),
    pin(
        "find",
        "recurrent:R1",
        "/recurrentschedules",
        &[("nextDate", "D+4")],
        97,
        "delete-menu-c-before-job",
        true,
    ),
    pin(
        "find",
        "recurrent:R2",
        "/recurrentschedules",
        &[("nextDate", "D+0")],
        97,
        "delete-menu-c-before-job",
        true,
    ),
    pin(
        "find",
        "recurrent:R3",
        "/recurrentschedules",
        &[("nextDate", "D+20")],
        97,
        "delete-menu-c-before-job",
        true,
    ),
    pin(
        "find",
        "recurrent:R4",
        "/recurrentschedules",
        &[("nextDate", "D+5")],
        97,
        "delete-menu-c-before-job",
        true,
    ),
    pin(
        "find",
        "schedule:from-R1",
        "/schedules",
        &[("date", "D+4"), ("menuUuid", "{{menu:Menu A}}")],
        98,
        "schedules-after-job",
        false,
    ),
    pin(
        "find",
        "schedule:from-R4",
        "/schedules",
        &[("date", "D+5"), ("menuUuid", "{{menu:Menu C}}")],
        98,
        "schedules-after-job",
        false,
    ),
];

/// Every rule of the manifest equals the table, field by field, and sits after the very case the
/// capture recorded before it (`after_case` is the file name of that step).
#[test]
fn the_25_bind_rules_are_pinned_to_the_capture() {
    let m = Manifest::load(&manifest_path()).unwrap();
    let sc = Scenario::load(&golden_dir()).unwrap();
    assert_eq!(m.binds.len(), PINNED.len());
    for (b, p) in m.binds.iter().zip(PINNED.iter()) {
        assert_eq!(
            b.step(),
            p.after_step,
            "{}: the step it runs after",
            p.label
        );
        let file = &sc.step(p.after_step).unwrap().file;
        assert!(
            file.ends_with(p.after_case),
            "{}: step {} is {file}, not {}",
            p.label,
            p.after_step,
            p.after_case
        );
        match b {
            Bind::Response { label, field, .. } => {
                assert_eq!(
                    (p.kind, p.label, field.as_str()),
                    ("response", label.as_str(), "uuid")
                );
            }
            Bind::Find {
                label,
                actor,
                path,
                conds,
                optional,
                ..
            } => {
                assert_eq!(p.kind, "find", "{label}");
                assert_eq!(
                    (label.as_str(), actor.as_str(), path.as_str()),
                    (p.label, "admin", p.path)
                );
                let want: std::collections::BTreeMap<String, String> = p
                    .conds
                    .iter()
                    .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                    .collect();
                assert_eq!(*conds, want, "{label}: the row it picks");
                assert_eq!(*optional, p.optional, "{label}: optional");
            }
            Bind::Rows {
                label,
                actor,
                path,
                key_field,
                ..
            } => {
                assert_eq!(p.kind, "rows", "{label}");
                assert_eq!(
                    (label.as_str(), actor.as_str(), path.as_str()),
                    (p.label, "admin", p.path)
                );
                assert_eq!(key_field, "scheduleUuid");
            }
        }
    }
}

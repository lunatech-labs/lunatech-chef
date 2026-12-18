//! U-00b1a: the labels of the golden files, bound before they are used, and the round trip
//! `norm(resolve(x)) == x` on every step; plus the details of the port of `Labels`.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;
use parity::labels::{Labels, Unbound};
use parity::manifest::{Bind, Manifest};
use parity::scenario::Scenario;
use parity::{golden_dir, manifest_path};
use regex::Regex;
use serde_json::{Value, json};

fn load() -> (Scenario, Manifest) {
    (
        Scenario::load(&golden_dir()).unwrap(),
        Manifest::load(&manifest_path()).unwrap(),
    )
}

fn day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 14).unwrap()
}

/// Every `{{label}}` in a JSON value's text, in order of appearance.
fn labels_in(v: &Value) -> Vec<String> {
    let re = Regex::new(r"\{\{([^{}]*)\}\}").unwrap();
    re.captures_iter(&v.to_string())
        .map(|c| c[1].to_owned())
        .collect()
}

/// The step at which a rule binds `label`, or `None`. A `rows` rule binds every label its
/// template yields from a bound `schedule:{suffix}` label (or a guest row of one).
fn bound_at(m: &Manifest, label: &str) -> Option<u32> {
    m.binds
        .iter()
        .filter_map(|b| match b {
            Bind::Response { label: l, step, .. } if l == label => Some(*step),
            Bind::Find {
                label: l,
                after_step,
                ..
            } if l == label => Some(*after_step),
            Bind::Rows {
                label: template,
                after_step,
                ..
            } => {
                let prefix = template.strip_suffix("{suffix}")?;
                let suffix = label.strip_prefix(prefix)?;
                // the rows are labelled from the label of their schedule, bound earlier
                let schedule = bound_at(m, &format!("schedule:{suffix}"))?;
                (schedule <= *after_step).then_some(*after_step)
            }
            _ => None,
        })
        .min()
}

#[test]
fn every_label_is_bound_before_it_is_used() {
    let (sc, m) = load();
    let synthetic: BTreeSet<&str> = m.synthetic.iter().map(String::as_str).collect();
    let discovered: BTreeSet<&str> = m.discovered.iter().map(String::as_str).collect();
    let mut named = BTreeSet::new();
    let mut first_input: BTreeMap<String, u32> = BTreeMap::new();
    let mut first_expected: BTreeMap<String, u32> = BTreeMap::new();
    for s in &sc.steps {
        for l in labels_in(&s.input_raw) {
            first_input.entry(l.clone()).or_insert(s.n);
            if synthetic.contains(l.as_str()) {
                continue;
            }
            assert!(
                !discovered.contains(l.as_str()),
                "step {}: {l} is only ever discovered",
                s.n
            );
            let at = bound_at(&m, &l)
                .unwrap_or_else(|| panic!("step {}: no rule binds input label {l}", s.n));
            assert!(
                at < s.n,
                "step {}: input label {l} is bound only after step {at}",
                s.n
            );
            named.insert(l);
        }
        for l in labels_in(&s.expected_raw) {
            first_expected.entry(l.clone()).or_insert(s.n);
            if synthetic.contains(l.as_str()) || discovered.contains(l.as_str()) {
                continue;
            }
            // the capture normalised at the end; a replay normalises step by step, so a rule
            // must have run by the end of the step whose response shows the label
            let at = bound_at(&m, &l).unwrap_or_else(|| panic!("step {}: no rule binds {l}", s.n));
            assert!(
                at <= s.n,
                "step {}: {l} is shown before its rule runs (after step {at})",
                s.n
            );
            named.insert(l);
        }
    }
    // 37 named labels, bound by rules; 4 sent at random; 3 found only in a response
    assert_eq!(named.len(), 37, "named labels: {named:?}");
    for l in &m.synthetic {
        assert!(first_input.contains_key(l), "{l} is never sent");
    }
    let sent_at: Vec<u32> = m.synthetic.iter().map(|l| first_input[l]).collect();
    assert_eq!(
        sent_at,
        [11, 19, 61, 87],
        "the steps that send a random UUID"
    );
    let recorded: Vec<u32> = m.synthetic.iter().map(|l| m.synthetic_steps[l]).collect();
    assert_eq!(
        recorded, sent_at,
        "the manifest records which step sends each"
    );
    let found_at: Vec<u32> = m.discovered.iter().map(|l| first_expected[l]).collect();
    assert_eq!(
        found_at,
        [120, 120, 120],
        "the unknowns found in a response"
    );
    assert!(m.discovered.iter().all(|l| !first_input.contains_key(l)));
    // the counter of discovered UUIDs continues after the four sent ones
    assert_eq!(m.discovered, ["new-5", "new-6", "new-7"]);
    // a rule whose label no golden file uses is reported, not failed (the optional recurrent ones)
    let unused: Vec<&str> = m
        .binds
        .iter()
        .filter_map(|b| match b {
            Bind::Find { label, .. } | Bind::Response { label, .. } if !named.contains(label) => {
                Some(label.as_str())
            }
            _ => None,
        })
        .collect();
    println!("rules whose label no golden file uses: {unused:?}");
}

/// Binds every label of the scenario to a fixed UUID, then checks `norm(resolve(x)) == x` on the
/// input and the expected response of every step.
#[test]
fn round_trip_over_all_202_steps() {
    let (sc, m) = load();
    let mut labels = Labels::new(m.pinned_day, u32::try_from(m.synthetic.len()).unwrap());
    let mut all = BTreeSet::new();
    for s in &sc.steps {
        all.extend(labels_in(&s.input_raw));
        all.extend(labels_in(&s.expected_raw));
    }
    for (i, l) in all.iter().enumerate() {
        if l.starts_with("new-") {
            labels.bind_synthetic(l).unwrap();
        } else {
            labels.bind(&format!("00000000-0000-4000-8000-{:012x}", i + 1), l);
        }
    }
    for s in &sc.steps {
        for (what, v) in [("input", &s.input_raw), ("expected", &s.expected_raw)] {
            let real = labels
                .resolve(v)
                .unwrap_or_else(|e| panic!("step {} {what}: {e}", s.n));
            assert!(
                labels_in(&real).is_empty(),
                "step {} {what}: a label is left",
                s.n
            );
            let back = labels.norm(&real);
            assert_eq!(&back, v, "step {} ({}) {what}", s.n, s.file);
        }
    }
    // the workbook cells carry dates as free text ("Rotterdam (D-34): ..."), not whole values
    let free_text = Regex::new(r"[A-Za-z(] ?D[+-][0-9]+\b").unwrap();
    for n in [79, 80, 118, 121] {
        let cells = sc.step(n).unwrap().expected_raw.to_string();
        assert!(
            free_text.is_match(&cells),
            "step {n}: no free-text D±n in the workbook cells"
        );
    }
    // DECODE was captured a day after the pinned day. Step 151's second `fromdate` is `D-2540`:
    // it is 2019-12-31 under the pin (2020-01-01 on the capture day), and the legacy ignores it
    // because the first value wins, so the one-day difference changes no answer.
    let s151 = labels.resolve(&sc.step(151).unwrap().input_raw).unwrap();
    assert!(s151.to_string().contains("fromdate=2019-12-31"), "{s151}");
}

// ---- the port of `Labels`, detail by detail (capture.py:49-90)

fn labels() -> Labels {
    Labels::new(day(), 4)
}

#[test]
fn dates_are_relative_to_the_pinned_day() {
    let l = labels();
    assert_eq!(l.date_label(2026, 12, 14).as_deref(), Some("D+0"));
    assert_eq!(l.date_label(2026, 12, 15).as_deref(), Some("D+1"));
    assert_eq!(l.date_label(2026, 11, 10).as_deref(), Some("D-34"));
    assert_eq!(l.date_label(2026, 2, 30), None, "an impossible date");
}

#[test]
fn text_rewrites_iso_dates_and_keeps_impossible_ones() {
    let mut l = labels();
    assert_eq!(l.text("from 2026-12-15 to 2026-12-14"), "from D+1 to D+0");
    assert_eq!(
        l.text("2026-13-40 and 2026-02-30"),
        "2026-13-40 and 2026-02-30"
    );
    assert_eq!(
        l.text("1999-12-31 and 2101-01-01x"),
        "1999-12-31 and 2101-01-01x",
        "20xx window"
    );
    assert_eq!(l.text("Rotterdam (2026-11-10): 2"), "Rotterdam (D-34): 2");
    assert_eq!(
        l.text("x2026-12-15"),
        "x2026-12-15",
        "a word boundary is needed"
    );
}

#[test]
fn arrays_are_dates_only_as_three_integers_of_the_window() {
    let mut l = labels();
    assert_eq!(l.norm(&json!([2026, 12, 15])), json!("D+1"));
    assert_eq!(l.norm(&json!([2026, 12, 15, 1])), json!([2026, 12, 15, 1]));
    assert_eq!(l.norm(&json!([1999, 12, 15])), json!([1999, 12, 15]));
    assert_eq!(l.norm(&json!([2026, 13, 15])), json!([2026, 13, 15]));
    assert_eq!(
        l.norm(&json!([2026, 2, 30])),
        json!([2026, 2, 30]),
        "impossible: kept"
    );
    assert_eq!(
        l.norm(&json!([2026.0, 12, 15])),
        json!([2026.0, 12, 15]),
        "a float is not an integer"
    );
    assert_eq!(
        l.norm(&json!([[2026, 12, 15], [2026, 12, 14]])),
        json!(["D+1", "D+0"])
    );
}

#[test]
fn norm_touches_values_only() {
    let mut l = labels();
    let uuid = "123e4567-e89b-12d3-a456-426614174000";
    let v = json!({ uuid: uuid, "2026-12-15": 2026, "n": [1, 2.5, true, null] });
    assert_eq!(
        l.norm(&v),
        json!({ uuid: "{{new-5}}", "2026-12-15": 2026, "n": [1, 2.5, true, null] }),
        "keys and numbers stay"
    );
}

#[test]
fn unknown_uuids_are_numbered_by_first_appearance_after_the_sent_ones() {
    let mut l = labels();
    let (a, b) = (
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
        "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
    );
    assert_eq!(
        l.text(&format!("{b} {a} {b}")),
        "{{new-5}} {{new-6}} {{new-5}}"
    );
    assert_eq!(
        l.text(&a.to_uppercase()),
        "{{new-6}}",
        "case is folded before the lookup"
    );
    l.bind(a, "office:Rotterdam");
    assert_eq!(l.text(a), "{{office:Rotterdam}}", "a bound label wins");
    // a replay that skips the steps sending new-1..4 still counts from 5
    assert_eq!(Labels::new(day(), 4).text(a), "{{new-5}}");
}

#[test]
fn the_uuid_pattern_has_no_word_boundary() {
    let mut l = labels();
    // it matches inside a longer run of hex digits, as the capture's pattern does
    assert_eq!(
        l.text("ff123e4567-e89b-12d3-a456-426614174000ff"),
        "ff{{new-5}}ff"
    );
}

#[test]
fn resolve_turns_labels_into_uuids_and_relative_dates_into_dates() {
    let mut l = labels();
    l.bind("123E4567-E89B-12D3-A456-426614174000", "office:Rotterdam");
    assert_eq!(
        l.resolve_text("/offices/{{office:Rotterdam}}?fromdate=D+1&to=D-34")
            .unwrap(),
        "/offices/123e4567-e89b-12d3-a456-426614174000?fromdate=2026-12-15&to=2026-11-10"
    );
    assert_eq!(l.resolve_text("{{nope}}"), Err(Unbound("nope".into())));
    assert_eq!(
        l.resolve_text("ID-1 D+x D+"),
        Ok("ID-1 D+x D+".into()),
        "not a relative date"
    );
    assert_eq!(
        l.resolve(&json!({"d": ["D+0", 5, null]})).unwrap(),
        json!({"d": ["2026-12-14", 5, null]})
    );
}

#[test]
fn synthetic_labels_get_fixed_uuids() {
    let mut l = labels();
    let a = l.bind_synthetic("new-1").unwrap();
    let b = l.bind_synthetic("new-2").unwrap();
    assert_ne!(a, b);
    assert_eq!(l.uuid_of("new-1"), Some(a.to_string().as_str()));
    assert_eq!(l.norm(&json!(a.to_string())), json!("{{new-1}}"));
    assert_eq!(l.bind_synthetic("office:X"), None);
}

#[test]
fn a_huge_relative_date_is_kept_as_text_not_a_panic() {
    let l = labels();
    for t in [
        "D+999999999999",
        "D+106751991167300",
        "D-106751991167301",
        "D+99999999999999999999",
        "D+3000000",
        "D-800000",
    ] {
        assert_eq!(l.resolve_text(t).unwrap(), t, "{t}");
    }
    // a UUID right after a short D+n is read as part of the number: that is text, not a date
    let uuid = "123e4567-e89b-12d3-a456-426614174000";
    let mut l2 = labels();
    l2.bind(uuid, "office:X");
    let r = l2.resolve_text("D+1{{office:X}}").unwrap();
    assert!(r.starts_with("D+1123e4567"), "{r}");
    // within the supported years it is a date
    assert_eq!(l.resolve_text("D+365").unwrap(), "2027-12-14");
}

#[test]
fn bind_synthetic_does_not_overflow() {
    let mut l = labels();
    assert!(l.bind_synthetic("new-18446744073709551615").is_some());
    assert!(l.bind_synthetic("new-18446744073709551616").is_none());
    // the number is kept whole: new-1001 is not new-1
    let (one, big) = (
        l.bind_synthetic("new-1").unwrap(),
        l.bind_synthetic("new-1001").unwrap(),
    );
    assert_ne!(one, big);
    assert_eq!(l.uuid_of("new-1001"), Some(big.to_string().as_str()));
    assert!(l.bind_synthetic("new-x").is_none());
}

/// `norm` walks a JSON object in key order; the capture numbered unknown UUIDs in the order they
/// appear in the text. `register_in_order` takes the text first.
#[test]
fn unknown_uuids_are_numbered_in_document_order() {
    let (b, a) = (
        "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
        "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
    );
    let raw = format!(r#"{{"b": "{b}", "a": "{a}"}}"#);
    let v: Value = serde_json::from_str(&raw).unwrap();
    let mut by_value = labels();
    assert_eq!(
        by_value.norm(&v),
        json!({"a": "{{new-5}}", "b": "{{new-6}}"}),
        "key order"
    );
    let mut by_text = labels();
    by_text.register_in_order(&raw);
    assert_eq!(
        by_text.norm(&v),
        json!({"a": "{{new-6}}", "b": "{{new-5}}"}),
        "document order"
    );
    // already-bound UUIDs keep their label
    let mut bound = labels();
    bound.bind(a, "office:A");
    bound.register_in_order(&raw);
    assert_eq!(
        bound.norm(&v),
        json!({"a": "{{office:A}}", "b": "{{new-5}}"})
    );
}

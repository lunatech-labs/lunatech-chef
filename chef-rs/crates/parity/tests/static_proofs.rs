//! U-00b1a: the scenario and the manifest, checked statically over all 202 steps (no server).

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use std::collections::{BTreeMap, BTreeSet};

use parity::manifest::Manifest;
use parity::scenario::{Body, Scenario};
use parity::scope::{in_scope, route_owner};
use parity::{golden_dir, manifest_path};

fn load() -> (Scenario, Manifest) {
    (
        Scenario::load(&golden_dir()).unwrap(),
        Manifest::load(&manifest_path()).unwrap(),
    )
}

#[test]
fn scenario_has_202_contiguous_steps_in_every_recorded_form() {
    let (sc, _) = load();
    let numbers: Vec<u32> = sc.steps.iter().map(|s| s.n).collect();
    assert_eq!(
        numbers,
        (1..=202).collect::<Vec<u32>>(),
        "contiguous, in capture order"
    );

    let reqs: Vec<_> = sc.steps.iter().filter_map(|s| s.request.as_ref()).collect();
    let count = |f: fn(&parity::scenario::Request) -> bool| reqs.iter().filter(|r| f(r)).count();
    assert_eq!(
        count(|r| matches!(r.body, Body::Json(_))),
        42,
        "body (JSON)"
    );
    assert_eq!(
        count(|r| matches!(r.body, Body::Text(_))),
        8,
        "rawBody (Slack, unquoted)"
    );
    assert_eq!(
        count(|r| matches!(r.body, Body::Bytes(_))),
        18,
        "rawBodyLatin1"
    );
    assert_eq!(
        count(|r| !r.headers.is_empty()),
        36,
        "recorded request headers"
    );
    assert_eq!(count(|r| r.path_encoding.is_some()), 1, "pathEncoding");
    let observe: Vec<u32> = sc
        .steps
        .iter()
        .filter(|s| s.request.is_none())
        .map(|s| s.n)
        .collect();
    assert_eq!(observe, [105], "the observe step");
    let workbooks: Vec<u32> = sc
        .steps
        .iter()
        .filter(|s| s.expected.is_workbook())
        .map(|s| s.n)
        .collect();
    assert_eq!(workbooks, [79, 80, 81, 118, 121, 160, 164]);
    assert_eq!(
        sc.steps
            .iter()
            .filter(|s| s.expected.headers.is_some())
            .count(),
        24,
        "recorded response headers"
    );
    // an empty body and no body are different (step 137 sends an empty body)
    let s137 = sc.step(137).unwrap().request.as_ref().unwrap();
    assert_eq!(s137.body, Body::Bytes(Vec::new()));
    let s1 = sc.step(1).unwrap().request.as_ref().unwrap();
    assert_eq!(s1.body, Body::None);
    // the Slack steps carry computed headers
    let s83 = sc.step(83).unwrap().request.as_ref().unwrap();
    assert_eq!(s83.headers["X-Slack-Signature"], "<computed>");
}

#[test]
fn every_step_has_exactly_one_known_owner() {
    let (sc, m) = load();
    assert_eq!(m.version, 1);
    let numbers: Vec<u32> = m.steps.iter().map(|s| s.step).collect();
    assert_eq!(
        numbers,
        (1..=202).collect::<Vec<u32>>(),
        "one entry per step, in order"
    );
    let units: BTreeSet<&str> = m.units.iter().map(String::as_str).collect();
    for meta in &m.steps {
        assert!(
            units.contains(meta.owner.as_str()),
            "step {}: unknown owner {}",
            meta.step,
            meta.owner
        );
        for r in &meta.requires {
            assert!(
                units.contains(r.as_str()),
                "step {}: unknown requires {r}",
                meta.step
            );
            assert_ne!(r, &meta.owner, "step {}: requires its own owner", meta.step);
        }
        for k in &meta.masks {
            assert!(
                m.masks.contains_key(k),
                "step {}: unknown mask {k}",
                meta.step
            );
        }
    }
    // every unit named is a row of the backlog
    let backlog = std::fs::read_to_string(golden_dir().join("../backlog.md")).unwrap();
    for u in &m.units {
        assert!(
            backlog.contains(&format!("| {u} |")),
            "{u} is not a backlog row"
        );
    }
    assert_eq!(sc.steps.len(), m.steps.len());
}

/// The route rule, written a second time in Rust, gives the owner of every step of DECODE; and the
/// owner of each other step is the one of its interface (backlog.md), with the A-03 exceptions.
#[test]
fn owners_follow_the_route_rule() {
    let (sc, m) = load();
    let mut table: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
    for s in &sc.steps {
        let meta = m.step(s.n).unwrap();
        table.entry(meta.owner.as_str()).or_default().push(s.n);
        let Some(r) = &s.request else { continue };
        if s.interface == "DECODE" {
            assert_eq!(
                meta.owner,
                route_owner(&r.method, &r.path),
                "step {}: {} {}",
                s.n,
                r.method,
                r.path
            );
        }
    }
    let by_interface = |i: &str| -> BTreeSet<&str> {
        sc.steps
            .iter()
            .filter(|s| s.interface == i && s.n != 7 && s.n != 8 && s.n != 10 && s.n != 11)
            .map(|s| m.step(s.n).unwrap().owner.as_str())
            .collect()
    };
    for (iface, owner) in [
        ("A-01", "U-00a"),
        ("CORS", "U-00a"),
        ("A-02", "U-09"),
        ("A-03", "U-03"),
        ("A-04", "U-01"),
        ("A-05", "U-02"),
        ("A-06", "U-02"),
        ("A-07", "U-02"),
        ("A-08", "U-04"),
        ("A-09", "U-04"),
        ("A-10", "U-06"),
        ("A-11", "U-04"),
        ("A-12", "U-04"),
        ("A-13", "U-06"),
        ("A-14", "U-06"),
        ("A-15", "U-06"),
        ("A-16", "U-06"),
        ("A-17", "U-03"),
        ("A-18", "U-07"),
        ("B-01", "U-05"),
        ("E-01", "U-08"),
    ] {
        assert_eq!(by_interface(iface), BTreeSet::from([owner]), "{iface}");
    }
    // backlog.md, "Golden steps owned outside their interface folder"
    for (step, owner) in [
        (7, "U-01"),
        (8, "U-04"),
        (9, "U-03"),
        (10, "U-07"),
        (11, "U-06"),
    ] {
        assert_eq!(m.step(step).unwrap().owner, owner, "A-03 step {step}");
    }
    // the steps that need another unit's state (backlog.md)
    let requires: BTreeMap<u32, Vec<&str>> = m
        .steps
        .iter()
        .filter(|s| !s.requires.is_empty())
        .map(|s| (s.step, s.requires.iter().map(String::as_str).collect()))
        .collect();
    assert_eq!(
        requires,
        BTreeMap::from([
            (91, vec!["U-09"]),
            (101, vec!["U-05"]),
            (102, vec!["U-05"]),
            (103, vec!["U-05"]),
            (104, vec!["U-05"]),
            (113, vec!["U-05"]),
            (114, vec!["U-05"]),
            (120, vec!["U-05"]),
        ])
    );
    println!("owners by unit:");
    for (u, steps) in &table {
        println!("  {u}: {} steps", steps.len());
    }
    println!("DECODE 172-202 by the route rule:");
    for s in sc.steps.iter().filter(|s| s.n >= 172) {
        let r = s.request.as_ref().unwrap();
        println!(
            "  {} {:6} {:<44} -> {}",
            s.n,
            r.method,
            r.path,
            m.step(s.n).unwrap().owner
        );
    }
}

/// The scope of each signed mask, written as code, equals the annotations of the manifest: every
/// annotated step is in scope, and every step in scope is annotated.
#[test]
fn mask_annotations_equal_the_scope_of_each_signed_mask() {
    let (sc, m) = load();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for s in &sc.steps {
        let meta = m.step(s.n).unwrap();
        for kind in m.masks.keys() {
            let annotated = meta.masks.contains(kind);
            assert_eq!(
                in_scope(kind, s),
                annotated,
                "step {} ({}): mask {kind}",
                s.n,
                s.file
            );
            *counts.entry(kind.as_str()).or_default() += usize::from(annotated);
        }
    }
    println!("mask annotations: {counts:?}");
    assert_eq!(counts["accepted-difference"], 2);
    assert_eq!(counts["post-offices-error-body"], 1);
}

#[test]
fn triggers_slack_variants_and_transforms_match_the_capture() {
    let (sc, m) = load();
    let triggers: Vec<(Option<u32>, Option<u32>, &str)> = m
        .triggers
        .iter()
        .map(|t| (t.before_step, t.at_step, t.name.as_str()))
        .collect();
    assert_eq!(
        triggers,
        [
            (Some(98), None, "recurrent-schedules"),
            (None, Some(105), "monthly-report")
        ]
    );
    for s in &sc.steps {
        let meta = m.step(s.n).unwrap();
        let slack = s.interface == "A-02";
        assert_eq!(
            meta.body_encoding.is_some(),
            slack && s.n <= 89 || (83..=90).contains(&s.n)
        );
        let expected = match s.n {
            88 => Some("wrong-secret"),
            89 => Some("stale-timestamp"),
            83..=87 | 90 => Some("valid"),
            _ => None,
        };
        assert_eq!(meta.slack.as_deref(), expected, "step {}", s.n);
    }
    assert_eq!(
        m.step(159).unwrap().path_transform.as_deref(),
        Some("encode-dash-in-uuid")
    );
    assert_eq!(
        m.step(83).unwrap().body_encoding.as_deref(),
        Some("slack-payload")
    );
}

#[test]
fn captured_days_and_the_pinned_day() {
    let (sc, m) = load();
    for s in &sc.steps {
        let range = m
            .ranges
            .iter()
            .find(|r| (r.from..=r.to).contains(&s.n))
            .unwrap();
        assert_eq!(s.captured_on, range.captured_on, "step {}", s.n);
    }
    // the clock of the replay is the capture day of the signed steps; DECODE (captured a day
    // later) does not depend on the day, which `labels_proofs` shows for D-2540 (step 151)
    assert_eq!(m.pinned_day, sc.steps[0].captured_on);
}

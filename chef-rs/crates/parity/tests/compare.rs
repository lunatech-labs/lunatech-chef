//! U-00b1b: the comparison. Every golden answer against itself, a mutation of each field, and
//! each signed mask both ways: what it allows, and what it must not hide.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use std::collections::BTreeSet;

use parity::compare::{Actual, compare, compare_observed};
use parity::labels::Labels;
use parity::manifest::Manifest;
use parity::outcome::{Diff, Outcome, Report};
use parity::scenario::{Scenario, Step};
use parity::{golden_dir, manifest_path};
use regex::Regex;
use serde_json::{Value, json};

struct World {
    sc: Scenario,
    m: Manifest,
}

fn world() -> World {
    World {
        sc: Scenario::load(&golden_dir()).unwrap(),
        m: Manifest::load(&manifest_path()).unwrap(),
    }
}

fn labels_in(v: &Value) -> Vec<String> {
    let re = Regex::new(r"\{\{([^{}]*)\}\}").unwrap();
    re.captures_iter(&v.to_string())
        .map(|c| c[1].to_owned())
        .collect()
}

/// A label map with every label of the golden bound to a fixed UUID (built once).
fn bound(w: &World) -> Labels {
    static BASE: std::sync::OnceLock<Labels> = std::sync::OnceLock::new();
    BASE.get_or_init(|| {
        let mut l = Labels::new(w.m.pinned_day, u32::try_from(w.m.synthetic.len()).unwrap());
        let mut all = BTreeSet::new();
        for s in &w.sc.steps {
            all.extend(labels_in(&s.input_raw));
            all.extend(labels_in(&s.expected_raw));
        }
        for (i, label) in all.iter().enumerate() {
            if label.starts_with("new-") {
                l.bind_synthetic(label).unwrap();
            } else {
                l.bind(&format!("00000000-0000-4000-8000-{:012x}", i + 1), label);
            }
        }
        l
    })
    .clone()
}

/// Jackson writes a date as `[y, m, d]`: a text date under a date key becomes an array again.
fn dates_as_arrays(v: &Value) -> Value {
    let re = Regex::new(r"^(\d{4})-(\d{2})-(\d{2})$").unwrap();
    match v {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, x)| {
                    if matches!(k.as_str(), "date" | "nextDate")
                        && let Some(c) = x.as_str().and_then(|s| re.captures(s))
                    {
                        let n = |i: usize| c[i].parse::<i64>().unwrap();
                        return (k.clone(), json!([n(1), n(2), n(3)]));
                    }
                    (k.clone(), dates_as_arrays(x))
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(dates_as_arrays).collect()),
        other => other.clone(),
    }
}

/// The answer a server gives when it answers exactly what the golden recorded.
fn answer(step: &Step, labels: &Labels) -> Actual {
    let e = &step.expected;
    let mut headers: Vec<(String, String)> = Vec::new();
    if let Some(ct) = e.content_type.as_deref().filter(|c| !c.is_empty()) {
        headers.push(("content-type".into(), ct.to_owned()));
    }
    for (name, value) in e.headers.iter().flatten() {
        if let Some(v) = value {
            headers.push((name.clone(), v.clone()));
        }
    }
    for (name, value) in e.cors_headers.iter().flatten() {
        if !headers.iter().any(|(n, _)| n == name) {
            headers.push((name.clone(), value.clone()));
        }
    }
    let (body, workbook) = if e.is_workbook() {
        (
            Vec::new(),
            Some(labels.resolve(&e.body["workbook"]).unwrap()),
        )
    } else {
        let bytes = match &e.body {
            Value::Null => Vec::new(),
            Value::String(s) => labels.resolve_text(s).unwrap().into_bytes(),
            other => serde_json::to_vec(&dates_as_arrays(&labels.resolve(other).unwrap())).unwrap(),
        };
        (bytes, None)
    };
    Actual {
        status: e.status.unwrap(),
        headers,
        body,
        workbook,
    }
}

fn run(w: &World, n: u32, actual: &Actual) -> Outcome {
    let step = w.sc.step(n).unwrap();
    let mut labels = bound(w);
    compare(step, w.m.step(n).unwrap(), &mut labels, actual)
}

fn expect_diff(outcome: &Outcome, field: &str) {
    match outcome {
        Outcome::Differs(d) => {
            assert!(
                d.iter().any(|x| x.field == field),
                "wanted a diff on {field}: {d:?}"
            );
        }
        other => panic!("wanted Differs on {field}, got {other:?}"),
    }
}

#[test]
fn every_golden_answer_matches_itself() {
    let w = world();
    let mut report = Report::default();
    for s in &w.sc.steps {
        let meta = w.m.step(s.n).unwrap();
        let mut labels = bound(&w);
        let outcome = if s.request.is_none() {
            let observed = labels.resolve(&s.expected_raw).unwrap();
            compare_observed(s, &mut labels, &observed)
        } else {
            let actual = answer(s, &labels);
            compare(s, meta, &mut labels, &actual)
        };
        report.steps.push((s.n, outcome));
    }
    let bad: Vec<_> = report
        .steps
        .iter()
        .filter(|(_, o)| *o != Outcome::Matched)
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");
    assert_eq!(report.counts().matched, 202);
    assert!(report.passes());
}

/// The date-form check is sound only if the golden holds a whole-string `D±n` under a date key and
/// nowhere else in a JSON body: only Jackson's date arrays can have produced one.
#[test]
fn whole_string_dates_sit_under_date_keys_only() {
    let w = world();
    let rel = Regex::new(r"^D[+-][0-9]+$").unwrap();
    fn walk(v: &Value, key: &str, rel: &Regex, out: &mut BTreeSet<(String, bool)>) {
        match v {
            Value::Object(m) => m.iter().for_each(|(k, x)| walk(x, k, rel, out)),
            Value::Array(a) => a.iter().for_each(|x| walk(x, key, rel, out)),
            Value::String(s) => {
                let date_key = matches!(key, "date" | "nextDate");
                if rel.is_match(s) || date_key {
                    out.insert((key.to_owned(), rel.is_match(s)));
                }
            }
            _ => {}
        }
    }
    let mut seen = BTreeSet::new();
    for s in &w.sc.steps {
        if s.expected.body.is_object() || s.expected.body.is_array() {
            walk(&s.expected.body, "", &rel, &mut seen);
        }
    }
    let keys: BTreeSet<&str> = seen.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(keys, BTreeSet::from(["date", "nextDate"]), "{seen:?}");
    assert!(
        seen.iter().all(|(_, whole)| *whole),
        "a date key holds something that is not D±n"
    );
}

#[test]
fn a_mutation_of_each_field_is_a_difference_that_names_the_field() {
    let w = world();
    let labels = bound(&w);
    let base = |n: u32| answer(w.sc.step(n).unwrap(), &labels);

    // status
    let mut a = base(16);
    a.status = 500;
    expect_diff(&run(&w, 16, &a), "status");
    // content type
    let mut a = base(16);
    a.headers.retain(|(n, _)| n != "content-type");
    a.headers.push(("content-type".into(), "text/plain".into()));
    expect_diff(&run(&w, 16, &a), "contentType");
    // a content type present where the golden has none
    let mut a = base(1);
    a.headers.push(("content-type".into(), "text/plain".into()));
    expect_diff(&run(&w, 1, &a), "contentType");
    // a body value
    let mut a = base(16);
    a.body = String::from_utf8(a.body)
        .unwrap()
        .replace("Rotterdam", "Rotterdamm")
        .into_bytes();
    expect_diff(&run(&w, 16, &a), "body");
    // a recorded header, present where the golden says absent (step 179: allow is null)
    let mut a = base(179);
    a.headers.push(("allow".into(), "GET".into()));
    expect_diff(&run(&w, 179, &a), "header allow");
    // CORS: an extra header, a missing one, a changed one, a duplicated one
    for edit in [
        (|a: &mut Actual| a.headers.push(("vary".into(), "Origin".into()))) as fn(&mut Actual),
        |a| a.headers.retain(|(n, _)| n != "access-control-max-age"),
        |a| {
            for h in a
                .headers
                .iter_mut()
                .filter(|(n, _)| n == "access-control-max-age")
            {
                h.1 = "1".into();
            }
        },
        |a| {
            a.headers
                .push(("access-control-max-age".into(), "86400".into()))
        },
    ] {
        let mut a = base(122);
        edit(&mut a);
        expect_diff(&run(&w, 122, &a), "corsHeaders");
    }
    // a date as text under a date key (before norm, `[y,m,d]` and `"y-m-d"` are the same)
    let mut a = base(42);
    let text: Value = serde_json::from_slice(&a.body).unwrap();
    let as_text = serde_json::to_string(&text).unwrap();
    let re = Regex::new(r"\[(\d{4}),(\d{1,2}),(\d{1,2})\]").unwrap();
    let iso = re.replace_all(&as_text, |c: &regex::Captures<'_>| {
        format!(
            "\"{}-{:02}-{:02}\"",
            &c[1],
            c[2].parse::<u32>().unwrap(),
            c[3].parse::<u32>().unwrap()
        )
    });
    assert_ne!(iso, as_text);
    a.body = iso.into_owned().into_bytes();
    match run(&w, 42, &a) {
        Outcome::Differs(d) => {
            assert!(
                d.iter()
                    .any(|x| x.field.starts_with("body[") && x.field.ends_with(".date")),
                "{d:?}"
            );
        }
        other => panic!("{other:?}"),
    }
    // an empty body is the golden's `null`
    let mut a = base(122);
    a.body = Vec::new();
    assert_eq!(run(&w, 122, &a), Outcome::Matched, "an empty body is null");
    // and a body where the golden has none is a difference
    a.body = b"x".to_vec();
    expect_diff(&run(&w, 122, &a), "body");
}

#[test]
fn the_workbook_needs_its_dump() {
    let w = world();
    let labels = bound(&w);
    let good = answer(w.sc.step(79).unwrap(), &labels);
    assert_eq!(run(&w, 79, &good), Outcome::Matched);
    let mut none = good.clone();
    none.workbook = None;
    assert!(
        matches!(run(&w, 79, &none), Outcome::Deferred(_)),
        "no double, no verdict"
    );
    let mut changed = good.clone();
    changed.workbook = Some(json!([{"sheet": "Week 1", "cells": {}}]));
    expect_diff(&run(&w, 79, &changed), "body.workbook");
    // not a workbook answer at all: compared as the body it is
    let mut error = good;
    error.status = 500;
    error.workbook = None;
    expect_diff(&run(&w, 79, &error), "status");
}

fn reordered(a: &Actual, f: impl FnOnce(&mut Vec<Value>)) -> Actual {
    let mut rows: Vec<Value> = serde_json::from_slice(&a.body).unwrap();
    f(&mut rows);
    Actual {
        body: serde_json::to_vec(&rows).unwrap(),
        ..a.clone()
    }
}

#[test]
fn order_free_lists_compare_as_multisets_and_hide_nothing_else() {
    let w = world();
    let labels = bound(&w);
    let base = answer(w.sc.step(16).unwrap(), &labels); // GET /offices, order-free
    let n = serde_json::from_slice::<Vec<Value>>(&base.body)
        .unwrap()
        .len();
    assert!(n >= 2);
    let swapped = reordered(&base, |r| r.reverse());
    match run(&w, 16, &swapped) {
        Outcome::MatchedMasked {
            masks,
            not_compared,
        } => {
            assert_eq!(masks, ["order-free"]);
            assert_eq!(not_compared, ["the order of the list"]);
        }
        other => panic!("{other:?}"),
    }
    // a changed row, a dropped row and an added duplicate are real differences
    let changed = reordered(&base, |r| r[0]["city"] = json!("Elsewhere"));
    expect_diff(&run(&w, 16, &changed), "body");
    let dropped = reordered(&base, |r| {
        r.pop();
    });
    expect_diff(&run(&w, 16, &dropped), "body");
    let duplicated = reordered(&base, |r| {
        let first = r[0].clone();
        r[1] = first;
    });
    expect_diff(&run(&w, 16, &duplicated), "body");
}

#[test]
fn dishes_in_a_menu_are_sorted_but_the_menus_and_the_dishes_are_compared_whole() {
    let w = world();
    let labels = bound(&w);
    // step 30: menus with `dishesUuids` (strings)
    let base = answer(w.sc.step(30).unwrap(), &labels);
    let menu_a = |a: &Actual| -> Vec<Value> { serde_json::from_slice(&a.body).unwrap() };
    let ids_reversed = reordered(&base, |r| {
        let ids = r[0]["dishesUuids"].as_array_mut().unwrap();
        assert!(ids.len() >= 2);
        ids.reverse();
    });
    assert!(matches!(
        run(&w, 30, &ids_reversed),
        Outcome::MatchedMasked { .. }
    ));
    // the order of the menus themselves is compared
    let menus_reversed = reordered(&base, |r| r.reverse());
    assert!(menu_a(&base).len() >= 2);
    expect_diff(&run(&w, 30, &menus_reversed), "body");
    // a different dish id is a difference
    let other_dish = reordered(&base, |r| r[0]["dishesUuids"][0] = json!("{{dish:Fish}}"));
    expect_diff(&run(&w, 30, &other_dish), "body");

    // step 33: menus with `dishes` (whole objects)
    let base33 = answer(w.sc.step(33).unwrap(), &labels);
    let dishes_reversed = reordered(&base33, |r| {
        r[0]["dishes"].as_array_mut().unwrap().reverse()
    });
    assert!(matches!(
        run(&w, 33, &dishes_reversed),
        Outcome::MatchedMasked { .. }
    ));
    // sorting by uuid alone must not hide a wrong name
    let wrong_name = reordered(&base33, |r| {
        r[0]["dishes"][0]["name"] = json!("Not that dish")
    });
    expect_diff(&run(&w, 33, &wrong_name), "body");
    let dropped = reordered(&base33, |r| {
        r[0]["dishes"].as_array_mut().unwrap().pop();
    });
    expect_diff(&run(&w, 33, &dropped), "body");
}

#[test]
fn date_lists_compare_in_date_order_with_equal_dates_as_a_set() {
    let w = world();
    let labels = bound(&w);
    // step 42: ascending; S1 and S2 share D+1
    let base = answer(w.sc.step(42).unwrap(), &labels);
    let rows: Vec<Value> = serde_json::from_slice(&base.body).unwrap();
    let key = |r: &Value| r["date"].clone();
    let tie = (0..rows.len() - 1)
        .find(|&i| rows[i]["date"] == rows[i + 1]["date"])
        .unwrap();
    // the rows of equal dates swapped: a masked match
    let swapped = reordered(&base, |r| r.swap(tie, tie + 1));
    assert!(
        matches!(run(&w, 42, &swapped), Outcome::MatchedMasked { .. }),
        "{:?}",
        key(&rows[tie])
    );
    // rows of different dates swapped: the order of dates is compared, so a difference
    let apart = (0..rows.len() - 1)
        .find(|&i| rows[i]["date"] != rows[i + 1]["date"])
        .unwrap();
    expect_diff(
        &run(&w, 42, &reordered(&base, |r| r.swap(apart, apart + 1))),
        "body",
    );
    // a whole list reversed: the direction is compared too
    expect_diff(&run(&w, 42, &reordered(&base, |r| r.reverse())), "body");
    // a changed date in one row, a changed field in a tied row
    let moved = reordered(&base, |r| r[tie]["date"] = json!("D+7"));
    expect_diff(&run(&w, 42, &moved), "body");
    let edited = reordered(&base, |r| {
        r[tie]["officeUuid"] = json!("{{office:Amsterdam}}")
    });
    expect_diff(&run(&w, 42, &edited), "body");
    // a row that has no parsable date is a difference, never a skip
    let undated = reordered(&base, |r| {
        r[0].as_object_mut().unwrap().remove("date");
    });
    expect_diff(&run(&w, 42, &undated), "body");
    // a descending list (step 50): the direction is part of what is compared
    let desc = answer(w.sc.step(50).unwrap(), &labels);
    let desc_rows: Vec<Value> = serde_json::from_slice(&desc.body).unwrap();
    if desc_rows.len() > 1 && desc_rows.first().map(key) != desc_rows.last().map(key) {
        expect_diff(&run(&w, 50, &reordered(&desc, |r| r.reverse())), "body");
    }
}

#[test]
fn masked_400s_skip_the_text_and_nothing_else() {
    let w = world();
    let labels = bound(&w);
    let base = answer(w.sc.step(131).unwrap(), &labels); // error-text
    // a different text: masked, and it says what it did not compare
    let mut other = base.clone();
    other.body = b"No suitable converter".to_vec();
    match run(&w, 131, &other) {
        Outcome::MatchedMasked {
            masks,
            not_compared,
        } => {
            assert_eq!(masks, ["error-text"]);
            assert_eq!(not_compared, ["the body text"]);
        }
        other => panic!("{other:?}"),
    }
    // the status, the content type (the decision of 2026-12-16) and the kind of body still count
    let mut status = other.clone();
    status.status = 415;
    expect_diff(&run(&w, 131, &status), "status");
    let mut ct = other.clone();
    ct.headers.retain(|(n, _)| n != "content-type");
    ct.headers
        .push(("content-type".into(), "application/json".into()));
    expect_diff(&run(&w, 131, &ct), "contentType");
    let mut object = other;
    object.body = br#"{"error":"x"}"#.to_vec();
    object.headers.retain(|(n, _)| n != "content-type");
    object
        .headers
        .push(("content-type".into(), "text/plain; charset=UTF-8".into()));
    // a JSON-looking text under text/plain is still text: masked
    assert!(matches!(
        run(&w, 131, &object),
        Outcome::MatchedMasked { .. }
    ));
    // an empty body is not text, and a JSON object under application/json is not the answer
    // the mask lets through: both are differences
    let mut empty = status.clone();
    empty.status = 400;
    empty.body = Vec::new();
    expect_diff(&run(&w, 131, &empty), "body");
    let json_object = with_header(
        &Actual {
            body: br#"{"error":"x"}"#.to_vec(),
            ..empty.clone()
        },
        "content-type",
        "application/json",
    );
    expect_diff(&run(&w, 131, &json_object), "contentType");
    // a step off an A-* route is not masked (170: the health check): the text is compared
    let health = answer(w.sc.step(170).unwrap(), &labels);
    let mut changed = health;
    changed.body = b"another text".to_vec();
    expect_diff(&run(&w, 170, &changed), "body");
}

#[test]
fn post_offices_error_body_needs_a_body() {
    let w = world();
    let labels = bound(&w);
    let base = answer(w.sc.step(15).unwrap(), &labels);
    let mut other = base.clone();
    other.body = br#"{"message":"another","trace":"x"}"#.to_vec();
    assert!(matches!(run(&w, 15, &other), Outcome::MatchedMasked { .. }));
    let mut empty = base;
    empty.body = Vec::new();
    expect_diff(&run(&w, 15, &empty), "body");
}

#[test]
fn an_accepted_difference_is_reported_as_one() {
    let w = world();
    let labels = bound(&w);
    let base = answer(w.sc.step(177).unwrap(), &labels);
    assert_eq!(
        run(&w, 177, &base),
        Outcome::Matched,
        "equal answers are a plain match"
    );
    let mut other = base;
    other.body = serde_json::to_vec(&json!({"uuid": "x"})).unwrap();
    match run(&w, 177, &other) {
        Outcome::AcceptedDifference(d) => assert!(d.iter().any(|x: &Diff| x.field == "body")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_report_passes_only_on_real_matches() {
    let steps = |o: Vec<Outcome>| Report {
        steps: o
            .into_iter()
            .enumerate()
            .map(|(i, o)| (i as u32, o))
            .collect(),
        ..Report::default()
    };
    let ok = steps(vec![
        Outcome::Matched,
        Outcome::MatchedMasked {
            masks: vec![],
            not_compared: vec![],
        },
        Outcome::AcceptedDifference(vec![]),
    ]);
    assert!(ok.passes());
    for bad in [
        Outcome::Differs(vec![]),
        Outcome::Failed("x".into()),
        Outcome::Blocked("x".into()),
        Outcome::Deferred("x".into()),
    ] {
        assert!(!steps(vec![Outcome::Matched, bad]).passes());
    }
    assert!(
        !Report::default().passes(),
        "a run of nothing is not a pass"
    );
    assert_eq!(ok.counts().matched_masked, 1);
}

/// The golden spells `text/plain; charset=UTF-8` (with a space) and `text/plain;charset=UTF-8`
/// (without); a server may say `Text/Plain; charset=utf-8`. The main type is what is compared.
#[test]
fn the_content_type_is_compared_by_main_type() {
    let w = world();
    let labels = bound(&w);
    let base = answer(w.sc.step(2).unwrap(), &labels); // 401, text/plain; charset=UTF-8
    for spelling in [
        "text/plain;charset=UTF-8",
        "Text/Plain; charset=utf-8",
        "text/plain",
        " text/plain ;x=1",
    ] {
        let mut a = base.clone();
        a.headers.retain(|(n, _)| n != "content-type");
        a.headers.push(("content-type".into(), spelling.into()));
        assert_eq!(run(&w, 2, &a), Outcome::Matched, "{spelling:?}");
    }
    let mut other = base;
    other.headers.retain(|(n, _)| n != "content-type");
    other
        .headers
        .push(("content-type".into(), "text/html".into()));
    expect_diff(&run(&w, 2, &other), "contentType");
}

fn with_header(a: &Actual, name: &str, value: &str) -> Actual {
    let mut a = a.clone();
    a.headers.retain(|(n, _)| n != name);
    a.headers.push((name.into(), value.into()));
    a
}

#[test]
fn jvm_parse_text_skips_the_text_and_nothing_else() {
    let w = world();
    let labels = bound(&w);
    for n in [35, 49, 149, 153, 161, 163] {
        let base = answer(w.sc.step(n).unwrap(), &labels);
        let mut other = base.clone();
        other.body = b"another JVM text".to_vec();
        match run(&w, n, &other) {
            Outcome::MatchedMasked { masks, .. } => {
                assert_eq!(masks, ["jvm-parse-text"], "step {n}");
            }
            o => panic!("step {n}: {o:?}"),
        }
        let mut status = other.clone();
        status.status = 200;
        expect_diff(&run(&w, n, &status), "status");
        expect_diff(
            &run(
                &w,
                n,
                &with_header(&other, "content-type", "application/json"),
            ),
            "contentType",
        );
        let mut empty = base;
        empty.body = Vec::new();
        expect_diff(&run(&w, n, &empty), "body");
    }
}

#[test]
fn post_offices_error_body_keeps_status_and_content_type() {
    let w = world();
    let labels = bound(&w);
    let base = answer(w.sc.step(15).unwrap(), &labels);
    let mut status = base.clone();
    status.status = 500;
    expect_diff(&run(&w, 15, &status), "status");
    expect_diff(
        &run(&w, 15, &with_header(&base, "content-type", "text/plain")),
        "contentType",
    );
}

#[test]
fn a_single_menu_object_has_its_dishes_sorted_too() {
    let w = world();
    let labels = bound(&w);
    let mut objects = 0;
    for n in [32, 34, 107] {
        let base = answer(w.sc.step(n).unwrap(), &labels);
        let mut body: Value = serde_json::from_slice(&base.body).unwrap();
        let Value::Object(map) = &mut body else {
            continue;
        };
        objects += 1;
        let key = if map.contains_key("dishes") {
            "dishes"
        } else {
            "dishesUuids"
        };
        let list = map.get_mut(key).unwrap().as_array_mut().unwrap();
        if list.len() < 2 {
            continue;
        }
        list.reverse();
        let reversed = Actual {
            body: serde_json::to_vec(&body).unwrap(),
            ..base.clone()
        };
        assert!(
            matches!(run(&w, n, &reversed), Outcome::MatchedMasked { .. }),
            "step {n}"
        );
        let mut dropped: Value = serde_json::from_slice(&base.body).unwrap();
        dropped[key].as_array_mut().unwrap().pop();
        let dropped = Actual {
            body: serde_json::to_vec(&dropped).unwrap(),
            ..base
        };
        expect_diff(&run(&w, n, &dropped), "body");
    }
    assert!(objects >= 1, "at least one golden menu body is an object");
}

#[test]
fn a_text_date_under_next_date_is_caught_too() {
    let w = world();
    let labels = bound(&w);
    let step =
        w.sc.steps
            .iter()
            .find(|s| {
                s.request.is_some()
                    && s.expected.status == Some(200)
                    && s.expected.body.to_string().contains("nextDate")
            })
            .expect("a golden step with a nextDate");
    let mut a = answer(step, &labels);
    let text = String::from_utf8(a.body).unwrap();
    let re = Regex::new(r#""nextDate":\[(\d{4}),(\d{1,2}),(\d{1,2})\]"#).unwrap();
    let iso = re.replace_all(&text, |c: &regex::Captures<'_>| {
        format!(
            r#""nextDate":"{}-{:02}-{:02}""#,
            &c[1],
            c[2].parse::<u32>().unwrap(),
            c[3].parse::<u32>().unwrap()
        )
    });
    assert_ne!(iso, text);
    a.body = iso.into_owned().into_bytes();
    match run(&w, step.n, &a) {
        Outcome::Differs(d) => {
            assert!(d.iter().any(|x| x.field.ends_with(".nextDate")), "{d:?}");
        }
        o => panic!("{o:?}"),
    }
}

#[test]
fn an_accepted_difference_in_the_status_is_reported_as_one() {
    let w = world();
    let labels = bound(&w);
    let mut a = answer(w.sc.step(178).unwrap(), &labels);
    a.status = 404;
    match run(&w, 178, &a) {
        Outcome::AcceptedDifference(d) => assert!(d.iter().any(|x| x.field == "status")),
        o => panic!("{o:?}"),
    }
}

#[test]
fn recorded_response_headers_are_compared_both_ways() {
    let w = world();
    let labels = bound(&w);
    // step 193 records `access-control-allow-origin: *` among its headers
    let recorded = w.sc.step(193).unwrap().expected.headers.as_ref().unwrap();
    assert!(recorded.contains_key("access-control-allow-origin"));
    let base = answer(w.sc.step(193).unwrap(), &labels);
    let mut missing = base.clone();
    missing
        .headers
        .retain(|(n, _)| n != "access-control-allow-origin");
    expect_diff(
        &run(&w, 193, &missing),
        "header access-control-allow-origin",
    );
    expect_diff(
        &run(
            &w,
            193,
            &with_header(
                &base,
                "access-control-allow-origin",
                "http://localhost:3000",
            ),
        ),
        "header access-control-allow-origin",
    );
}

#[test]
fn a_workbook_with_no_dump_still_reports_what_differs() {
    let w = world();
    let labels = bound(&w);
    let mut a = answer(w.sc.step(79).unwrap(), &labels);
    a.workbook = None;
    assert!(
        matches!(run(&w, 79, &a), Outcome::Deferred(_)),
        "a clean rest is deferred"
    );
    // a workbook content type that is not the golden's main type: reported, not deferred
    let odd = with_header(&a, "content-type", "application/x.spreadsheetml");
    expect_diff(&run(&w, 79, &odd), "contentType");
}

/// A different or masked answer must not take `new-N` numbers: one odd step cannot shift the
/// numbering of the steps after it.
#[test]
fn a_masked_text_or_a_difference_does_not_advance_the_labels() {
    let w = world();
    let stray = "deadbeef-dead-4eef-8eef-deadbeefdead";
    let other = "cafebabe-cafe-4abe-8abe-cafebabecafe";
    let labels = bound(&w);
    // a masked text holding a UUID
    let mut l = labels.clone();
    let mut a = answer(w.sc.step(35).unwrap(), &l);
    a.body = format!("Key (id)=({stray}) not found").into_bytes();
    assert!(matches!(
        compare(w.sc.step(35).unwrap(), w.m.step(35).unwrap(), &mut l, &a),
        Outcome::MatchedMasked { .. }
    ));
    assert_eq!(l.text(other), "{{new-5}}", "the masked text took no number");
    // a difference holding a UUID
    let mut l = labels.clone();
    let mut a = answer(w.sc.step(16).unwrap(), &l);
    a.body = format!(r#"[{{"uuid":"{stray}","city":"x"}}]"#).into_bytes();
    assert!(matches!(
        compare(w.sc.step(16).unwrap(), w.m.step(16).unwrap(), &mut l, &a),
        Outcome::Differs(_)
    ));
    assert_eq!(l.text(other), "{{new-5}}", "a difference took no number");
}

/// A step that matches does advance them: step 120's `new-5..7` are numbered by first appearance.
#[test]
fn a_match_numbers_the_unknown_uuids_it_shows() {
    let w = world();
    let full = bound(&w);
    let mut partial = Labels::new(w.m.pinned_day, 4);
    let mut all = BTreeSet::new();
    for s in &w.sc.steps {
        all.extend(labels_in(&s.input_raw));
        all.extend(labels_in(&s.expected_raw));
    }
    for label in all.iter().filter(|l| !w.m.discovered.contains(l)) {
        if label.starts_with("new-") {
            partial.bind_synthetic(label).unwrap();
        } else {
            partial.bind(full.uuid_of(label).unwrap(), label);
        }
    }
    // the answer holds the full map's UUIDs for new-5..7: unknown to `partial`, so numbered 5, 6, 7
    let a = answer(w.sc.step(120).unwrap(), &full);
    let mut l = partial.clone();
    let outcome = compare(w.sc.step(120).unwrap(), w.m.step(120).unwrap(), &mut l, &a);
    assert!(
        matches!(outcome, Outcome::Matched | Outcome::MatchedMasked { .. }),
        "{outcome:?}"
    );
    assert_eq!(l.text("cafebabe-cafe-4abe-8abe-cafebabecafe"), "{{new-8}}");
}

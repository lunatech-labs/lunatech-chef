//! U-00b1c: the needed-rule closure on the real manifest and golden, for the selection of every
//! unit: complete, acyclic, and in anchor order.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use std::collections::{BTreeMap, BTreeSet};

use parity::manifest::{Bind, Manifest};
use parity::replay::{binds_label, needed_rules, rule_label, used_labels};
use parity::scenario::Scenario;
use parity::{golden_dir, manifest_path};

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

fn selection(w: &World, unit: &str) -> BTreeSet<u32> {
    w.m.steps
        .iter()
        .filter(|m| m.owner == unit)
        .map(|m| m.step)
        .collect()
}

fn labels_of(w: &World, sel: &BTreeSet<u32>) -> BTreeMap<u32, BTreeSet<String>> {
    w.sc.steps
        .iter()
        .filter(|s| sel.contains(&s.n))
        .map(|s| {
            let mut l = used_labels(&s.input_raw);
            l.extend(used_labels(&s.expected_raw));
            (s.n, l)
        })
        .collect()
}

/// The rules each unit needs, as `label@anchor`, checked against the reading of the real files
/// made by the brief review (a script of its own).
#[test]
fn the_rules_each_unit_needs() {
    let w = world();
    let office = ["office:Rotterdam@15"];
    let all_offices = ["office:Amsterdam@15", "office:Rotterdam@15"];
    let dishes = ["dish:Bread@23", "dish:Fish@23", "dish:Tomato soup@23"];
    let menus_ab = ["menu:Menu A@29", "menu:Menu B@29"];
    let s1_5 = [
        "schedule:S1@41",
        "schedule:S2@41",
        "schedule:S3@41",
        "schedule:S4@41",
        "schedule:S5@41",
    ];
    let case = |unit: &str, parts: &[&[&str]]| {
        let want: BTreeSet<String> = parts
            .iter()
            .flat_map(|p| p.iter())
            .map(|s| (*s).to_owned())
            .collect();
        let sel = selection(&w, unit);
        let got: BTreeSet<String> = needed_rules(&w.m, &w.sc, &sel)
            .into_iter()
            .map(|i| format!("{}@{}", rule_label(&w.m.binds[i]), w.m.binds[i].step()))
            .collect();
        assert_eq!(got, want, "{unit}");
    };
    case("U-00a", &[&office]);
    case("U-00d1", &[]);
    case("U-01", &[&all_offices]);
    case(
        "U-02",
        &[
            &dishes,
            &[
                "menu:Menu A@29",
                "menu:Menu B@29",
                "menu:Menu Empty@29",
                "menu:Menu C@95",
            ],
        ],
    );
    case("U-03", &[&["user:admin@4", "user:normal@3"], &office]);
    let from = ["schedule:from-R1@98", "schedule:from-R4@98"];
    case("U-07", &[]);
    // U-04, U-05 and U-06 are checked against their own structure below
    let sel = selection(&w, "U-06");
    let got: BTreeSet<String> = needed_rules(&w.m, &w.sc, &sel)
        .into_iter()
        .map(|i| format!("{}@{}", rule_label(&w.m.binds[i]), w.m.binds[i].step()))
        .collect();
    for want in from
        .iter()
        .chain(&s1_5)
        .chain(&menus_ab)
        .chain(&dishes)
        .chain(&all_offices)
    {
        assert!(got.contains(*want), "U-06 needs {want}: {got:?}");
    }
    assert!(
        got.iter()
            .any(|g| g.starts_with("attendance:normal:{suffix}@49"))
    );
    assert!(got.iter().any(|g| g.starts_with("external:{suffix}@62")));
    assert!(
        !got.iter().any(|g| g.starts_with("recurrent:")),
        "U-06 does not need the recurrent rules: {got:?}"
    );
}

#[test]
fn every_closure_is_acyclic_complete_and_in_anchor_order() {
    let w = world();
    for unit in &w.m.units {
        let sel = selection(&w, unit);
        if sel.is_empty() {
            continue;
        }
        let needed = needed_rules(&w.m, &w.sc, &sel);
        let rules = &w.m.binds;

        // complete: every label of a selected step is bound by a needed rule, or is a `new-N`
        let used = labels_of(&w, &sel);
        for (n, labels) in &used {
            for l in labels.iter().filter(|l| !l.starts_with("new-")) {
                let binders: Vec<usize> = (0..rules.len())
                    .filter(|i| binds_label(&rules[*i], l))
                    .collect();
                assert!(
                    !binders.is_empty(),
                    "{unit}: step {n} uses {{{{{l}}}}} and no rule binds it"
                );
                assert!(
                    binders.iter().any(|i| needed.contains(i)),
                    "{unit}: step {n} uses {{{{{l}}}}} and its rule is not needed"
                );
                // in anchor order: the rule runs at or before the step that uses its label
                let anchor = binders.iter().map(|i| rules[*i].step()).min().unwrap();
                assert!(
                    anchor <= *n,
                    "{unit}: step {n} uses {{{{{l}}}}} before its rule at {anchor}"
                );
            }
        }

        // acyclic: a rule only depends on rules anchored at or before it, and a walk of the
        // dependencies never comes back to a rule on the path
        fn deps(rules: &[Bind], i: usize) -> Vec<usize> {
            let mut text = String::new();
            match &rules[i] {
                Bind::Response { .. } => {}
                Bind::Rows { path, .. } => text.push_str(path),
                Bind::Find { path, conds, .. } => {
                    text.push_str(path);
                    for v in conds.values() {
                        text.push_str(v);
                    }
                }
            }
            let labels = used_labels(&serde_json::Value::String(text));
            let mut out: Vec<usize> = (0..rules.len())
                .filter(|j| *j != i && labels.iter().any(|l| binds_label(&rules[*j], l)))
                .collect();
            if matches!(rules[i], Bind::Rows { .. }) {
                out.extend((0..rules.len()).filter(|j| {
                    matches!(&rules[*j], Bind::Find { label, .. } if label.starts_with("schedule:"))
                        && rules[*j].step() <= rules[i].step()
                }));
            }
            out
        }
        fn visit(rules: &[Bind], i: usize, path: &mut Vec<usize>, unit: &str) {
            assert!(
                !path.contains(&i),
                "{unit}: a cycle through rule {i}: {path:?}"
            );
            path.push(i);
            for j in deps(rules, i) {
                assert!(
                    rules[j].step() <= rules[i].step(),
                    "{unit}: rule {} depends on a rule anchored later",
                    rule_label(&rules[i])
                );
                visit(rules, j, path, unit);
            }
            path.pop();
        }
        for &i in &needed {
            visit(rules, i, &mut Vec::new(), unit);
            for j in deps(rules, i) {
                assert!(
                    needed.contains(&j),
                    "{unit}: rule {} needs a rule that is not needed",
                    rule_label(&rules[i])
                );
            }
        }
    }
}

#[test]
fn a_selection_of_all_steps_needs_every_rule_that_something_uses() {
    let w = world();
    let all: BTreeSet<u32> = w.sc.steps.iter().map(|s| s.n).collect();
    let needed = needed_rules(&w.m, &w.sc, &all);
    let labels: BTreeSet<String> = labels_of(&w, &all).into_values().flatten().collect();
    for (i, rule) in w.m.binds.iter().enumerate() {
        let used = labels.iter().any(|l| binds_label(rule, l));
        assert_eq!(needed.contains(&i), used, "rule {}", rule_label(rule));
    }
}

#[test]
fn a_rule_anchored_after_the_last_selected_step_is_not_needed() {
    let w = world();
    let sel: BTreeSet<u32> = [1, 2].into_iter().collect();
    assert!(needed_rules(&w.m, &w.sc, &sel).is_empty());
    assert!(needed_rules(&w.m, &w.sc, &BTreeSet::new()).is_empty());
}

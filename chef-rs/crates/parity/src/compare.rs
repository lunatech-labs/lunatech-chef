//! The judgement of a server's answer against the golden: exact, except where a signed mask
//! allows a difference (`parity.md`, annotated per step in the manifest). The comparison
//! reports; it never relaxes anything the manifest does not say.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::client::HttpResponse;
use crate::labels::Labels;
use crate::manifest::StepMeta;
use crate::outcome::{Diff, Outcome};
use crate::scenario::{Step, parse_body};

/// What a server answered, ready to compare.
#[derive(Debug, Clone)]
pub struct Actual {
    pub status: u16,
    /// Lower-case names, one entry per header line.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// The cell dump of a workbook body (`dump_xlsx`), when the caller has a double for it.
    pub workbook: Option<Value>,
}

impl From<HttpResponse> for Actual {
    fn from(r: HttpResponse) -> Self {
        Actual {
            status: r.status,
            headers: r.headers,
            body: r.body,
            workbook: None,
        }
    }
}

impl Actual {
    fn first(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// Every value joined by `, `; `None` when absent, `Some("")` for an empty value.
    fn joined(&self, name: &str) -> Option<String> {
        let values: Vec<&str> = self
            .headers
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
            .collect();
        (!values.is_empty()).then(|| values.join(", "))
    }
}

/// `text/plain; charset=UTF-8` and `text/plain;charset=UTF-8` are the same: the main type only.
fn main_type(content_type: &str) -> String {
    content_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

/// Jackson writes a `LocalDate` as an array. `norm` makes `[y,m,d]` and `"y-m-d"` the same `D±n`,
/// so a text date under a date key is caught on the raw value, before `norm`.
const DATE_KEYS: [&str; 2] = ["date", "nextDate"];

fn text_date_paths(v: &Value, path: &str, out: &mut Vec<String>) {
    match v {
        Value::Object(map) => {
            for (k, x) in map {
                let here = format!("{path}.{k}");
                if DATE_KEYS.contains(&k.as_str()) && x.is_string() {
                    out.push(here.clone());
                }
                text_date_paths(x, &here, out);
            }
        }
        Value::Array(items) => {
            for (i, x) in items.iter().enumerate() {
                text_date_paths(x, &format!("{path}[{i}]"), out);
            }
        }
        _ => {}
    }
}

/// What a mask decided about a body.
enum Verdict {
    Equal,
    Masked {
        mask: String,
        not_compared: &'static str,
    },
    Different,
}

fn canon(v: &Value) -> String {
    v.to_string()
}

fn same_multiset(a: &[Value], b: &[Value]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let (mut x, mut y): (Vec<String>, Vec<String>) =
        (a.iter().map(canon).collect(), b.iter().map(canon).collect());
    x.sort_unstable();
    y.sort_unstable();
    x == y
}

/// The menu object's dish lists in a canonical order: `dishesUuids` as strings, `dishes` by
/// (uuid label, then the row's JSON text). Whole rows stay compared; nothing is dropped.
fn sort_menu(v: &Value) -> Value {
    let Value::Object(map) = v else {
        return v.clone();
    };
    let mut map = map.clone();
    if let Some(Value::Array(ids)) = map.get_mut("dishesUuids") {
        ids.sort_by_key(|x| x.as_str().map(str::to_owned).unwrap_or_else(|| canon(x)));
    }
    if let Some(Value::Array(dishes)) = map.get_mut("dishes") {
        dishes.sort_by_key(|d| {
            (
                d.get("uuid")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                canon(d),
            )
        });
    }
    Value::Object(map)
}

/// The offset of a row's `date` (`D+5` is 5), or `None` when the row has no such date.
fn date_key(row: &Value) -> Option<i64> {
    row.get("date")?.as_str()?.strip_prefix('D')?.parse().ok()
}

/// Rows in the same order of dates, equal dates as a set: the date offsets must be equal element
/// by element, and the rows within each run of equal dates the same multiset.
fn date_order_set_equal(expected: &[Value], actual: &[Value]) -> bool {
    if expected.len() != actual.len() {
        return false;
    }
    let (Some(ek), Some(ak)): (Option<Vec<i64>>, Option<Vec<i64>>) = (
        expected.iter().map(date_key).collect(),
        actual.iter().map(date_key).collect(),
    ) else {
        return false;
    };
    if ek != ak {
        return false;
    }
    let mut start = 0;
    while start < ek.len() {
        let mut end = start + 1;
        while end < ek.len() && ek[end] == ek[start] {
            end += 1;
        }
        if !same_multiset(&expected[start..end], &actual[start..end]) {
            return false;
        }
        start = end;
    }
    true
}

fn body_verdict(masks: &[String], expected: &Value, actual: &Value) -> Verdict {
    if expected == actual {
        return Verdict::Equal;
    }
    for mask in masks {
        let allowed = match mask.as_str() {
            // the body text is not compared; an answer that is not text at all is
            "error-text" | "jvm-parse-text" => {
                (expected.is_string() && actual.is_string()).then_some("the body text")
            }
            "post-offices-error-body" => (!actual.is_null()).then_some("the body content"),
            "order-free" => match (expected, actual) {
                (Value::Array(e), Value::Array(a)) if same_multiset(e, a) => {
                    Some("the order of the list")
                }
                _ => None,
            },
            "order-free-dishes" => {
                let menus = |v: &Value| match v {
                    Value::Array(items) => Value::Array(items.iter().map(sort_menu).collect()),
                    other => sort_menu(other),
                };
                (menus(expected) == menus(actual)).then_some("the order of the dishes in a menu")
            }
            "date-order-set" => match (expected, actual) {
                (Value::Array(e), Value::Array(a)) if date_order_set_equal(e, a) => {
                    Some("the order of rows with equal dates")
                }
                _ => None,
            },
            _ => None,
        };
        if let Some(not_compared) = allowed {
            return Verdict::Masked {
                mask: mask.clone(),
                not_compared,
            };
        }
    }
    Verdict::Different
}

/// The headers of a CORS answer, as the capture filtered them (`cors_case`).
fn cors_headers(actual: &Actual) -> BTreeMap<String, String> {
    let mut names: Vec<&str> = actual
        .headers
        .iter()
        .map(|(n, _)| n.as_str())
        .filter(|n| n.starts_with("access-control-") || *n == "vary" || *n == "allow")
        .collect();
    names.sort_unstable();
    names.dedup();
    names
        .into_iter()
        .filter_map(|n| actual.joined(n).map(|v| (n.to_owned(), v)))
        .collect()
}

/// Compares `actual` with the golden of `step`. Status and content type are always compared; the
/// body is compared exactly unless a mask of the manifest says otherwise.
///
/// `labels` is only advanced when the step passes and its body was really compared: the `new-N`
/// numbers a different or masked answer would take (a UUID inside an error text) are not
/// handed out, so one odd step cannot shift the numbering of the steps after it.
pub fn compare(step: &Step, meta: &StepMeta, labels: &mut Labels, actual: &Actual) -> Outcome {
    let mut scratch = labels.clone();
    let (outcome, text_masked) = judge(step, meta, &mut scratch, actual);
    if matches!(outcome, Outcome::Matched | Outcome::MatchedMasked { .. }) && !text_masked {
        *labels = scratch;
    }
    outcome
}

/// The masks that let the body text through unread.
const TEXT_MASKS: [&str; 3] = ["error-text", "jvm-parse-text", "post-offices-error-body"];

/// The comparison itself, on a label map it may advance. The flag says a text mask was used.
fn judge(step: &Step, meta: &StepMeta, labels: &mut Labels, actual: &Actual) -> (Outcome, bool) {
    let mut text_masked = false;
    let outcome = judge_inner(step, meta, labels, actual, &mut text_masked);
    (outcome, text_masked)
}

fn judge_inner(
    step: &Step,
    meta: &StepMeta,
    labels: &mut Labels,
    actual: &Actual,
    text_masked: &mut bool,
) -> Outcome {
    if step.request.is_none() {
        return Outcome::Deferred("an observe step is compared by `compare_observed`".into());
    }
    let exp = &step.expected;
    let mut diffs: Vec<Diff> = Vec::new();
    let mut masked: Vec<(String, &'static str)> = Vec::new();

    if Some(actual.status) != exp.status {
        diffs.push(Diff::new("status", json!(exp.status), json!(actual.status)));
    }

    let actual_ct = actual.first("content-type").unwrap_or("");
    let expected_ct = exp.content_type.as_deref().unwrap_or("");
    if main_type(actual_ct) != main_type(expected_ct) {
        diffs.push(Diff::new(
            "contentType",
            json!(expected_ct),
            json!(actual_ct),
        ));
    }

    // the body
    let workbook_answer =
        exp.is_workbook() && actual.status == 200 && actual_ct.contains("spreadsheetml");
    // a workbook answer with no dump is judged on everything else first: a difference found
    // there is reported, and only a clean rest is deferred
    let mut missing_dump = false;
    if workbook_answer {
        match &actual.workbook {
            None => missing_dump = true,
            Some(dump) => {
                let want = exp.body.get("workbook").cloned().unwrap_or(Value::Null);
                let got = labels.norm(dump);
                if want != got {
                    diffs.push(Diff::new("body.workbook", want, got));
                }
            }
        }
    } else {
        if let Ok(text) = std::str::from_utf8(&actual.body) {
            labels.register_in_order(text);
        }
        let parsed = parse_body(actual_ct, &actual.body);
        let mut text_dates = Vec::new();
        text_date_paths(&parsed, "$", &mut text_dates);
        for path in text_dates {
            diffs.push(Diff::new(
                format!("body{}", path.trim_start_matches('$')),
                json!("a date as [y, m, d]"),
                json!("a date as text"),
            ));
        }
        let got = labels.norm(&parsed);
        match body_verdict(&meta.masks, &exp.body, &got) {
            Verdict::Equal => {}
            Verdict::Masked { mask, not_compared } => {
                *text_masked |= TEXT_MASKS.contains(&mask.as_str());
                masked.push((mask, not_compared));
            }
            Verdict::Different => diffs.push(Diff::new("body", exp.body.clone(), got)),
        }
    }

    // the recorded response headers (`null` is absent)
    if let Some(recorded) = &exp.headers {
        for (name, want) in recorded {
            let got = actual.joined(name);
            if got != *want {
                diffs.push(Diff::new(format!("header {name}"), json!(want), json!(got)));
            }
        }
    }
    // the CORS headers, as a whole set
    if let Some(want) = &exp.cors_headers {
        let got = cors_headers(actual);
        if *want != got {
            diffs.push(Diff::new("corsHeaders", json!(want), json!(got)));
        }
    }

    if !diffs.is_empty() {
        return if meta.masks.iter().any(|m| m == "accepted-difference") {
            Outcome::AcceptedDifference(diffs)
        } else {
            Outcome::Differs(diffs)
        };
    }
    if missing_dump {
        return Outcome::Deferred("the workbook dump is U-00b2's".into());
    }
    if masked.is_empty() {
        Outcome::Matched
    } else {
        Outcome::MatchedMasked {
            masks: masked.iter().map(|(m, _)| m.clone()).collect(),
            not_compared: masked.iter().map(|(_, n)| (*n).to_owned()).collect(),
        }
    }
}

/// An observe step (105: a mail a job sends): what the caller observed, normalised, against
/// what the golden recorded.
pub fn compare_observed(step: &Step, labels: &mut Labels, observed: &Value) -> Outcome {
    // like `compare`: on a copy, kept only when the answer matched
    let mut scratch = labels.clone();
    let got = scratch.norm(observed);
    if got == step.expected_raw {
        *labels = scratch;
        Outcome::Matched
    } else {
        Outcome::Differs(vec![Diff::new("observed", step.expected_raw.clone(), got)])
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{Verdict, body_verdict};

    fn dish(uuid: &str, name: &str) -> Value {
        json!({"uuid": uuid, "name": name})
    }

    fn menu(dishes: Vec<Value>) -> Value {
        json!({"uuid": "{{menu:A}}", "name": "A", "dishes": dishes})
    }

    /// Two dishes may carry the same uuid label with different contents. The sort breaks the tie on
    /// the whole row, so their order is free; a different row is still a difference.
    #[test]
    fn dishes_with_the_same_uuid_are_ordered_by_their_whole_row() {
        let masks = vec!["order-free-dishes".to_owned()];
        let (a, b, c) = (dish("{{d}}", "a"), dish("{{d}}", "b"), dish("{{e}}", "c"));
        let one = menu(vec![a.clone(), b.clone(), c.clone()]);
        let other = menu(vec![b.clone(), c.clone(), a.clone()]);
        assert!(matches!(
            body_verdict(&masks, &one, &other),
            Verdict::Masked { .. }
        ));
        let another = menu(vec![a, dish("{{d}}", "changed"), c]);
        assert!(matches!(
            body_verdict(&masks, &one, &another),
            Verdict::Different
        ));
    }
}

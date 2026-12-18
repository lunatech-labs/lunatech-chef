//! The harness manifest (`manifest.json`): what the capture did that the golden files do not
//! record. The golden files are never edited; this file is the data a replay needs next to them.

use std::collections::BTreeMap;
use std::path::Path;

use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::Value;

use crate::labels::{Labels, Unbound};
use crate::scenario::LoadError;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub version: u32,
    /// The day the replay's clock is pinned to (Europe/Amsterdam).
    pub pinned_day: NaiveDate,
    pub ranges: Vec<Range>,
    /// The units of `backlog.md`.
    pub units: Vec<String>,
    /// Each signed mask or accepted difference of `parity.md` that a step can be annotated with.
    pub masks: BTreeMap<String, String>,
    #[serde(default)]
    pub comparison: Value,
    /// The random UUIDs the scenario sends (`new-1..4`).
    pub synthetic: Vec<String>,
    /// The step that sends each of them first.
    pub synthetic_steps: BTreeMap<String, u32>,
    /// How a Slack request is signed (`capture.py:280-290`).
    pub slack: SlackSigning,
    /// What the capture started from and ran, which the golden files do not say.
    pub capture: CaptureFacts,
    /// UUIDs found only in a response (`new-5..7`, step 120).
    pub discovered: Vec<String>,
    pub triggers: Vec<Trigger>,
    pub steps: Vec<StepMeta>,
    pub binds: Vec<Bind>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SlackSigning {
    pub secret: String,
    pub wrong_secret: String,
    pub stale_seconds: u32,
    pub timestamp: String,
    pub signed: String,
    pub wire_body: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaptureFacts {
    pub start_state: String,
    pub recurrent_job_second: u32,
    pub monthly_report_second: u32,
    pub report_month: String,
    pub actors: Vec<String>,
    pub see: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Range {
    pub from: u32,
    pub to: u32,
    pub captured_on: NaiveDate,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trigger {
    pub before_step: Option<u32>,
    pub at_step: Option<u32>,
    pub name: String,
}

/// The Slack request variants of the capture (`capture.py:464-477`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SlackVariant {
    Valid,
    WrongSecret,
    StaleTimestamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BodyEncoding {
    SlackPayload,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PathTransform {
    EncodeDashInUuid,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepMeta {
    pub step: u32,
    /// Exactly one unit: the one that owns the route the step resolves to.
    pub owner: String,
    /// Other units whose state the step needs.
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub masks: Vec<String>,
    pub path_transform: Option<PathTransform>,
    pub body_encoding: Option<BodyEncoding>,
    pub slack: Option<SlackVariant>,
    pub note: Option<String>,
}

/// One way the capture learned a UUID (`L.add`).
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Bind {
    /// The UUID is a field of the response of the step itself (`/me`).
    Response {
        step: u32,
        field: String,
        label: String,
    },
    /// After `after_step`, ask `path` as `actor`; the first row whose fields equal `conds`.
    Find {
        after_step: u32,
        actor: String,
        path: String,
        #[serde(rename = "where")]
        conds: BTreeMap<String, String>,
        label: String,
        #[serde(default)]
        optional: bool,
    },
    /// After `after_step`, ask `path` as `actor`; every row is labelled from the label of the
    /// UUID in `key_field`: `{suffix}` is what follows the last `:` of that label, or `?`.
    Rows {
        after_step: u32,
        actor: String,
        path: String,
        key_field: String,
        label: String,
    },
}

impl Bind {
    /// The step after whose response this rule runs; the rule applies from that step's own
    /// normalisation (the capture normalised everything at the end).
    pub fn step(&self) -> u32 {
        match self {
            Bind::Response { step, .. } => *step,
            Bind::Find { after_step, .. } | Bind::Rows { after_step, .. } => *after_step,
        }
    }
}

impl Manifest {
    pub fn load(path: &Path) -> Result<Manifest, LoadError> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| LoadError(format!("{}: {e}", path.display())))?;
        serde_json::from_str(&text).map_err(|e| LoadError(format!("{}: {e}", path.display())))
    }

    pub fn step(&self, n: u32) -> Option<&StepMeta> {
        self.steps.iter().find(|s| s.step == n)
    }
}

/// A rule that found nothing to bind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindError {
    /// A label the rule needs is not bound yet.
    Unbound(Unbound),
    /// No row matches and the rule is not optional.
    NoRow(String),
    /// The matching row has no UUID.
    NoUuid(String),
}

impl std::fmt::Display for BindError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BindError::Unbound(u) => u.fmt(f),
            BindError::NoRow(label) => write!(f, "no row for {{{{{label}}}}}"),
            BindError::NoUuid(label) => write!(f, "the row for {{{{{label}}}}} has no uuid"),
        }
    }
}

impl From<Unbound> for BindError {
    fn from(u: Unbound) -> Self {
        BindError::Unbound(u)
    }
}

/// `YYYY-MM-DD` of a Jackson `[y, m, d]` array.
fn iso_of_array(items: &[Value]) -> Option<String> {
    let [y, m, d] = items else { return None };
    Some(format!(
        "{:04}-{:02}-{:02}",
        y.as_i64()?,
        m.as_i64()?,
        d.as_i64()?
    ))
}

/// `8-4-4-4-12` hex digits: what a resolved label looks like.
fn looks_like_uuid(s: &str) -> bool {
    s.len() == 36
        && s.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

/// A row field against a wanted (already resolved) text: a UUID without case, any other string
/// exactly (the capture compared with `==`), a date array as ISO text, anything else by its JSON
/// text.
fn field_matches(field: &Value, want: &str) -> bool {
    match field {
        Value::String(s) if looks_like_uuid(want) => s.eq_ignore_ascii_case(want),
        Value::String(s) => s == want,
        Value::Array(items) => iso_of_array(items).is_some_and(|iso| iso == want),
        other => other.to_string().eq(want),
    }
}

/// `find(items, **conds)`: the first row whose every field equals its condition; conditions
/// may hold labels and `D±n` (resolved against `labels` first). Rows are never normalised, so no
/// `new-N` is handed out while looking.
pub fn find_row<'a>(
    rows: &'a Value,
    conds: &BTreeMap<String, String>,
    labels: &Labels,
) -> Result<Option<&'a Value>, Unbound> {
    let wanted: Vec<(&String, String)> = conds
        .iter()
        .map(|(k, v)| Ok((k, labels.resolve_text(v)?)))
        .collect::<Result<_, Unbound>>()?;
    Ok(rows.as_array().and_then(|rows| {
        rows.iter().find(|row| {
            wanted
                .iter()
                .all(|(k, want)| row.get(k.as_str()).is_some_and(|f| field_matches(f, want)))
        })
    }))
}

fn uuid_field(row: &Value) -> Option<&str> {
    row.get("uuid").and_then(Value::as_str)
}

impl Bind {
    /// Runs a `Find` or `Rows` rule on the list `rows` a learn query returned, and binds what it
    /// finds. Returns how many labels it bound.
    pub fn learn(&self, rows: &Value, labels: &mut Labels) -> Result<usize, BindError> {
        match self {
            Bind::Find {
                conds,
                label,
                optional,
                ..
            } => {
                let Some(row) = find_row(rows, conds, labels)? else {
                    return if *optional {
                        Ok(0)
                    } else {
                        Err(BindError::NoRow(label.clone()))
                    };
                };
                let uuid = uuid_field(row).ok_or_else(|| BindError::NoUuid(label.clone()))?;
                labels.bind(uuid, label);
                Ok(1)
            }
            Bind::Rows {
                key_field, label, ..
            } => {
                let mut bound = 0;
                for row in rows.as_array().map_or(&[][..], Vec::as_slice) {
                    let Some(uuid) = uuid_field(row) else {
                        continue;
                    };
                    let key = row
                        .get(key_field.as_str())
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let suffix = labels
                        .label_of(key)
                        .map_or("?", |l| l.rsplit(':').next().unwrap_or("?"))
                        .to_owned();
                    labels.bind(uuid, &label.replace("{suffix}", &suffix));
                    bound += 1;
                }
                Ok(bound)
            }
            Bind::Response { .. } => Ok(0),
        }
    }

    /// Runs a `Response` rule on the body of its step.
    pub fn from_response(&self, body: &Value, labels: &mut Labels) -> Result<usize, BindError> {
        let Bind::Response { field, label, .. } = self else {
            return Ok(0);
        };
        let uuid = body
            .get(field.as_str())
            .and_then(Value::as_str)
            .ok_or_else(|| BindError::NoUuid(label.clone()))?;
        labels.bind(uuid, label);
        Ok(1)
    }
}

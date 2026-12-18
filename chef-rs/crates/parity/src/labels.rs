//! Labels and dates, ported from the capture script (`capture.py`, `Labels`, lines 49-90).
//!
//! A golden file holds no UUID and no date. Every UUID is a label (`{{office:Rotterdam}}`, or
//! `{{new-N}}` for one the scenario never named, numbered by first appearance); every date is
//! `D±n` days from the capture day. [`Labels::norm`] turns real values into labels (what the
//! capture did, and what the replay does to a response); [`Labels::resolve`] turns labels into
//! real values (what the replay does to an input).

use std::collections::HashMap;
use std::sync::LazyLock;

use chrono::{Datelike, Duration, NaiveDate};
use regex::{Captures, Regex};
use serde_json::Value;
use uuid::Uuid;

// The patterns are constants: a failure to compile is a bug found by the first test.
#[allow(clippy::expect_used)]
static UUID_RE: LazyLock<Regex> = LazyLock::new(|| {
    // No word boundary, as in the capture: it also matches inside a longer run of hex digits.
    Regex::new(r"[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}")
        .expect("UUID pattern")
});
#[allow(clippy::expect_used)]
static DATE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(20[0-9][0-9])-([0-9][0-9])-([0-9][0-9])\b").expect("date pattern")
});
#[allow(clippy::expect_used)]
static REL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bD[+-][0-9]+\b").expect("relative date pattern"));
#[allow(clippy::expect_used)]
static LABEL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{([^{}]*)\}\}").expect("label pattern"));

/// A label that no UUID is bound to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unbound(pub String);

impl std::fmt::Display for Unbound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unbound label {{{{{}}}}}", self.0)
    }
}

/// The label map of one replay, and the pinned day.
#[derive(Debug, Clone)]
pub struct Labels {
    today: NaiveDate,
    by_uuid: HashMap<String, String>,
    by_label: HashMap<String, String>,
    /// The highest `new-N` handed out so far (the capture's `unknown` counter).
    unknown: u32,
}

impl Labels {
    /// `synthetic` is how many random UUIDs the scenario itself sends (`new-1..new-N`): the
    /// counter for UUIDs discovered in a response continues after them.
    pub fn new(today: NaiveDate, synthetic: u32) -> Labels {
        Labels {
            today,
            by_uuid: HashMap::new(),
            by_label: HashMap::new(),
            unknown: synthetic,
        }
    }

    pub fn today(&self) -> NaiveDate {
        self.today
    }

    /// A replay moves the pinned day to the capture day of each step (`manifest.ranges`).
    pub fn set_today(&mut self, today: NaiveDate) {
        self.today = today;
    }

    /// Whether any label that starts with `prefix` is bound (a caller's seed of a `Rows` rule).
    pub fn has_prefix(&self, prefix: &str) -> bool {
        self.by_label.keys().any(|l| l.starts_with(prefix))
    }

    /// `L.add(uuid, label)`: an empty UUID is ignored; the UUID is lower-cased.
    pub fn bind(&mut self, uuid: &str, label: &str) {
        if uuid.is_empty() {
            return;
        }
        let uuid = uuid.to_lowercase();
        self.by_uuid.insert(uuid.clone(), label.to_owned());
        self.by_label.insert(label.to_owned(), uuid);
    }

    /// Binds `new-N` (a UUID the scenario sends) to a fixed, recognisable UUID.
    pub fn bind_synthetic(&mut self, label: &str) -> Option<Uuid> {
        let n: u64 = label.strip_prefix("new-")?.parse().ok()?;
        let uuid = Uuid::from_u128(0x6e65_7700_0000_4000_8000_0000_0000_0000 + u128::from(n));
        self.bind(&uuid.to_string(), label);
        Some(uuid)
    }

    pub fn uuid_of(&self, label: &str) -> Option<&str> {
        self.by_label.get(label).map(String::as_str)
    }

    pub fn label_of(&self, uuid: &str) -> Option<&str> {
        self.by_uuid.get(&uuid.to_lowercase()).map(String::as_str)
    }

    /// `_label`: an unnamed UUID gets `new-N`, stable by first appearance.
    fn label_for(&mut self, uuid: &str) -> String {
        let uuid = uuid.to_lowercase();
        if let Some(label) = self.by_uuid.get(&uuid) {
            return label.clone();
        }
        self.unknown += 1;
        let label = format!("new-{}", self.unknown);
        self.by_uuid.insert(uuid.clone(), label.clone());
        self.by_label.insert(label.clone(), uuid);
        label
    }

    /// Numbers the UUIDs of `raw` that no label is bound to, in the order they appear in the text.
    ///
    /// `serde_json` keeps object keys sorted, so [`Labels::norm`] visits `{"b": U1, "a": U2}` as
    /// a, b; the capture numbered them in document order (Python dicts keep insertion order).
    /// A caller that has the raw response text calls this first, then [`Labels::norm`].
    pub fn register_in_order(&mut self, raw: &str) {
        for m in UUID_RE.find_iter(raw) {
            self.label_for(m.as_str());
        }
    }

    /// `_date`: `D+n` / `D-n` / `D+0`; `None` for an impossible date.
    pub fn date_label(&self, year: i32, month: u32, day: u32) -> Option<String> {
        let date = NaiveDate::from_ymd_opt(year, month, day)?;
        Some(format!("D{:+}", (date - self.today).num_days()))
    }

    /// `text`: UUIDs to labels, then ISO dates to `D±n`; an impossible date stays as it was.
    pub fn text(&mut self, s: &str) -> String {
        let with_labels = UUID_RE.replace_all(s, |c: &Captures<'_>| {
            format!("{{{{{}}}}}", self.label_for(&c[0]))
        });
        DATE_RE
            .replace_all(&with_labels, |c: &Captures<'_>| {
                let part = |i: usize| c[i].parse::<u32>().ok();
                match (c[1].parse::<i32>().ok(), part(2), part(3)) {
                    (Some(y), Some(m), Some(d)) => {
                        self.date_label(y, m, d).unwrap_or_else(|| c[0].to_owned())
                    }
                    _ => c[0].to_owned(),
                }
            })
            .into_owned()
    }

    /// `norm`: values only (never object keys, never numbers). An array of three integers with a
    /// year of 2000-2100 and a month of 1-12 is a Jackson date (`[y, m, d]`).
    pub fn norm(&mut self, v: &Value) -> Value {
        match v {
            Value::String(s) => Value::String(self.text(s)),
            Value::Array(items) => {
                if let [y, m, d] = items.as_slice()
                    && let (Some(y), Some(m), Some(d)) = (y.as_i64(), m.as_i64(), d.as_i64())
                    && (2000..=2100).contains(&y)
                    && (1..=12).contains(&m)
                    && let (Ok(y), Ok(m), Ok(d)) =
                        (i32::try_from(y), u32::try_from(m), u32::try_from(d))
                    && let Some(label) = self.date_label(y, m, d)
                {
                    return Value::String(label);
                }
                Value::Array(items.iter().map(|x| self.norm(x)).collect())
            }
            Value::Object(map) => {
                Value::Object(map.iter().map(|(k, x)| (k.clone(), self.norm(x))).collect())
            }
            other => other.clone(),
        }
    }

    /// The inverse of [`Labels::text`]: `{{label}}` to its UUID, then `D±n` to an ISO date.
    pub fn resolve_text(&self, s: &str) -> Result<String, Unbound> {
        let mut out = String::with_capacity(s.len());
        let mut last = 0;
        for c in LABEL_RE.captures_iter(s) {
            let whole = c.get(0).map_or(0..0, |m| m.range());
            out.push_str(&s[last..whole.start]);
            let label = &c[1];
            out.push_str(
                self.uuid_of(label)
                    .ok_or_else(|| Unbound(label.to_owned()))?,
            );
            last = whole.end;
        }
        out.push_str(&s[last..]);
        Ok(REL_RE
            .replace_all(&out, |c: &Captures<'_>| {
                // a huge offset, or a date beyond year 9999, stays as the text it was
                c[0][1..]
                    .parse::<i64>()
                    .ok()
                    .and_then(Duration::try_days)
                    .and_then(|d| self.today.checked_add_signed(d))
                    .filter(|d| (0..=9999).contains(&d.year()))
                    .map_or_else(|| c[0].to_owned(), |d| d.format("%Y-%m-%d").to_string())
            })
            .into_owned())
    }

    /// [`Labels::resolve_text`] over the values of a JSON value.
    pub fn resolve(&self, v: &Value) -> Result<Value, Unbound> {
        Ok(match v {
            Value::String(s) => Value::String(self.resolve_text(s)?),
            Value::Array(items) => Value::Array(
                items
                    .iter()
                    .map(|x| self.resolve(x))
                    .collect::<Result<_, _>>()?,
            ),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(k, x)| Ok((k.clone(), self.resolve(x)?)))
                    .collect::<Result<_, Unbound>>()?,
            ),
            other => other.clone(),
        })
    }
}

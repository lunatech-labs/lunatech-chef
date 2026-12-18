//! What a replayed step came to, and the report of a run.

use serde_json::Value;

/// One field that differs: what the golden says, and what the server answered (normalised).
#[derive(Debug, Clone, PartialEq)]
pub struct Diff {
    pub field: String,
    pub expected: Value,
    pub actual: Value,
}

impl Diff {
    pub fn new(field: impl Into<String>, expected: Value, actual: Value) -> Diff {
        Diff {
            field: field.into(),
            expected,
            actual,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Every compared field is equal.
    Matched,
    /// Equal except where a signed mask allows a difference, and the exact comparison would
    /// have failed. `not_compared` says what the mask let through.
    MatchedMasked {
        masks: Vec<String>,
        not_compared: Vec<String>,
    },
    /// The step is an accepted difference (`parity.md`) and the answers differ.
    AcceptedDifference(Vec<Diff>),
    /// A real difference.
    Differs(Vec<Diff>),
    /// The request could not be completed (refused, reset, timeout, malformed answer).
    Failed(String),
    /// Not run: a step of another unit, or one that needs a double that is not there yet.
    Deferred(String),
    /// Could not run: a unit it requires is not built, a label no rule can bind, no token.
    Blocked(String),
}

impl Outcome {
    /// Only these count towards a passing run.
    pub fn passes(&self) -> bool {
        matches!(
            self,
            Outcome::Matched | Outcome::MatchedMasked { .. } | Outcome::AcceptedDifference(_)
        )
    }
}

/// What a bind rule did during a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleRun {
    pub label: String,
    /// The step after whose response the rule runs.
    pub anchor: u32,
    /// `bound 1`, `seeded` (the caller had bound it), `optional: no row found`, or the reason it
    /// failed.
    pub result: String,
}

#[derive(Debug, Clone, Default)]
pub struct Report {
    pub steps: Vec<(u32, Outcome)>,
    /// Steps that were not run, with the reason; never a failure.
    pub skipped: Vec<(u32, String)>,
    /// The bind rules that were needed, in the order they ran.
    pub rules: Vec<RuleRun>,
}

/// How many steps came to each outcome.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Counts {
    pub matched: usize,
    pub matched_masked: usize,
    pub accepted_difference: usize,
    pub differs: usize,
    pub failed: usize,
    pub deferred: usize,
    pub blocked: usize,
}

impl Report {
    pub fn counts(&self) -> Counts {
        let mut c = Counts::default();
        for (_, o) in &self.steps {
            match o {
                Outcome::Matched => c.matched += 1,
                Outcome::MatchedMasked { .. } => c.matched_masked += 1,
                Outcome::AcceptedDifference(_) => c.accepted_difference += 1,
                Outcome::Differs(_) => c.differs += 1,
                Outcome::Failed(_) => c.failed += 1,
                Outcome::Deferred(_) => c.deferred += 1,
                Outcome::Blocked(_) => c.blocked += 1,
            }
        }
        c
    }

    /// A run passes when every step it ran passed and it ran at least one: `Failed`, `Differs`,
    /// `Blocked` and `Deferred` never count as a pass.
    pub fn passes(&self) -> bool {
        !self.steps.is_empty() && self.steps.iter().all(|(_, o)| o.passes())
    }

    /// Counts, then every step that is not a pass with its reason or diffs.
    pub fn summary(&self) -> String {
        let c = self.counts();
        let mut out = format!(
            "{} run: {} matched, {} masked, {} accepted difference, {} differ, {} failed, {} deferred, {} blocked; {} skipped\n",
            self.steps.len(),
            c.matched,
            c.matched_masked,
            c.accepted_difference,
            c.differs,
            c.failed,
            c.deferred,
            c.blocked,
            self.skipped.len()
        );
        for (n, o) in self.steps.iter().filter(|(_, o)| !o.passes()) {
            out.push_str(&format!("  step {n}: {o:?}\n"));
        }
        out
    }
}

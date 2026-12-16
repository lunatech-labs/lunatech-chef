//! The replay loop (`capture.py` `main()`, `:300-670`): walks the golden scenario in order,
//! sends the steps that are selected, learns the labels they need, and judges every answer.
//!
//! Binding is lazy: a bind rule runs only when a selected step needs a label it binds (directly,
//! or through another needed rule), once, at its anchor, and never over a label the caller has
//! seeded. A rule that cannot run leaves its labels unbound with the reason, and the steps that
//! need them are `Blocked`, never `Differs`.
//!
//! The order inside one step `n`, selected or not:
//! `Hooks::before` → triggers of `n` → (selected) token, request, answer → the needed rules
//! anchored at `n` → (selected) `compare` → `Hooks::after`.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;
use std::pin::Pin;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use crate::client::{ClientConfig, HttpRequest, send};
use crate::compare::{Actual, compare, compare_observed};
use crate::labels::Labels;
use crate::manifest::{Bind, Manifest};
use crate::outcome::{Outcome, Report, RuleRun};
use crate::request::{BuildContext, BuildError, build};
use crate::scenario::{Scenario, Step};

#[allow(clippy::expect_used)] // a constant pattern: a failure to compile is found by the first test
static LABEL_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{([^{}]*)\}\}").expect("label pattern"));

/// A future the traits below return. Public traits never use `async fn` (rustc's
/// `async_fn_in_trait` lint fails `-D warnings`).
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Bearer tokens, asked once per request. `anonymous` is never asked.
pub trait Tokens: Send + Sync {
    /// `Ok(None)`: this actor has no token (its steps are `Blocked`).
    fn token<'a>(&'a self, actor: &'a str) -> BoxFuture<'a, Result<Option<String>, String>>;
}

/// No actor has a token.
pub struct NoTokens;

impl Tokens for NoTokens {
    fn token<'a>(&'a self, _actor: &'a str) -> BoxFuture<'a, Result<Option<String>, String>> {
        Box::pin(async { Ok(None) })
    }
}

/// Fixed tokens by actor.
pub struct StaticTokens(pub BTreeMap<String, String>);

impl Tokens for StaticTokens {
    fn token<'a>(&'a self, actor: &'a str) -> BoxFuture<'a, Result<Option<String>, String>> {
        Box::pin(async move { Ok(self.0.get(actor).cloned()) })
    }
}

/// What the caller does around the walk. Every method has a no-op default.
pub trait Hooks: Send {
    /// Before step `n`: seed the effect of a step the replay does not run, bind labels for state
    /// the caller built itself (`labels.bind(uuid, label)`).
    fn before<'a>(
        &'a mut self,
        _step: u32,
        _labels: &'a mut Labels,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    /// After step `n` was judged.
    fn after<'a>(
        &'a mut self,
        _step: u32,
        _labels: &'a mut Labels,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    /// A job the capture started at this point (`recurrent-schedules` before step 98,
    /// `monthly-report` at step 105), whatever the selection. The caller runs it against its own
    /// state and clock, or ignores it when the unit is not built.
    fn trigger<'a>(&'a mut self, _name: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }

    /// The mail the monthly job sent (step 105, an observe step); `None` without a double.
    fn observe<'a>(&'a mut self, _step: u32) -> BoxFuture<'a, Option<Value>> {
        Box::pin(async { None })
    }

    /// The cell dump of a workbook answer (`dump_xlsx`); `None` without a double.
    fn workbook<'a>(&'a mut self, _body: &'a [u8]) -> BoxFuture<'a, Option<Value>> {
        Box::pin(async { None })
    }

    /// The instant, in Unix seconds, that the service under test reads from its own clock (Slack
    /// signatures). Default: the system clock. A pinned service needs a pinned instant.
    fn now(&self) -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
    }
}

/// Hooks that do nothing.
pub struct NoHooks;

impl Hooks for NoHooks {}

/// Which steps to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selection {
    /// The steps one unit owns (`manifest.steps[].owner`).
    Unit(String),
    Steps(Vec<u32>),
    All,
}

/// A run that cannot start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplayError(pub String);

impl std::fmt::Display for ReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// The labels (`{{name}}`) in the text of a JSON value.
pub fn used_labels(v: &Value) -> BTreeSet<String> {
    LABEL_RE
        .captures_iter(&v.to_string())
        .map(|c| c[1].to_owned())
        .collect()
}

fn labels_in_text(s: &str) -> BTreeSet<String> {
    LABEL_RE.captures_iter(s).map(|c| c[1].to_owned()).collect()
}

/// The label (or label template, `attendance:normal:{suffix}`) a rule binds.
pub fn rule_label(rule: &Bind) -> &str {
    match rule {
        Bind::Response { label, .. } | Bind::Find { label, .. } | Bind::Rows { label, .. } => label,
    }
}

/// Whether `rule` binds `label`.
pub fn binds_label(rule: &Bind, label: &str) -> bool {
    let template = rule_label(rule);
    match template.split_once("{suffix}") {
        Some((prefix, _)) => label.len() > prefix.len() && label.starts_with(prefix),
        None => template == label,
    }
}

fn is_schedule_rule(rule: &Bind) -> bool {
    matches!(rule, Bind::Find { label, .. } if label.starts_with("schedule:"))
}

/// The labels a rule needs before it can run (its path and conditions).
fn rule_label_deps(rule: &Bind) -> BTreeSet<String> {
    match rule {
        Bind::Response { .. } => BTreeSet::new(),
        Bind::Rows { path, .. } => labels_in_text(path),
        Bind::Find { path, conds, .. } => {
            let mut deps = labels_in_text(path);
            for v in conds.values() {
                deps.extend(labels_in_text(v));
            }
            deps
        }
    }
}

/// The rules (indices into `manifest.binds`) the steps `selected` need: the rules that bind a
/// label of one of them, the rules those use, and for a `Rows` rule every `schedule:*` rule
/// anchored at or before it. Rules anchored after the last selected step are not needed.
pub fn needed_rules(
    manifest: &Manifest,
    scenario: &Scenario,
    selected: &BTreeSet<u32>,
) -> BTreeSet<usize> {
    let Some(&last) = selected.iter().max() else {
        return BTreeSet::new();
    };
    let rules = &manifest.binds;
    let mut need: BTreeSet<usize> = BTreeSet::new();
    let mut labels: Vec<String> = Vec::new();
    for step in scenario.steps.iter().filter(|s| selected.contains(&s.n)) {
        labels.extend(used_labels(&step.input_raw));
        labels.extend(used_labels(&step.expected_raw));
    }
    let mut work: Vec<usize> = Vec::new();
    let take = |label: &str, need: &mut BTreeSet<usize>, work: &mut Vec<usize>| {
        if label.starts_with("new-") {
            return;
        }
        for (i, rule) in rules.iter().enumerate() {
            if rule.step() <= last && binds_label(rule, label) && need.insert(i) {
                work.push(i);
            }
        }
    };
    for l in &labels {
        take(l, &mut need, &mut work);
    }
    while let Some(i) = work.pop() {
        for l in rule_label_deps(&rules[i]) {
            take(&l, &mut need, &mut work);
        }
        if matches!(rules[i], Bind::Rows { .. }) {
            for (j, other) in rules.iter().enumerate() {
                if is_schedule_rule(other) && other.step() <= rules[i].step() && need.insert(j) {
                    work.push(j);
                }
            }
        }
    }
    need
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum RuleState {
    Bound(usize),
    Seeded,
    Failed(String),
}

/// A replay of the golden scenario against a server.
pub struct Replay<'a> {
    pub scenario: &'a Scenario,
    pub manifest: &'a Manifest,
    /// `host:port` of the service under test.
    pub addr: String,
    pub client: ClientConfig,
    /// The units the caller says are built; a step that `requires` another is `Blocked`.
    pub built: BTreeSet<String>,
}

impl<'a> Replay<'a> {
    pub fn new(
        scenario: &'a Scenario,
        manifest: &'a Manifest,
        addr: impl Into<String>,
        client: ClientConfig,
        built: impl IntoIterator<Item = &'a str>,
    ) -> Replay<'a> {
        Replay {
            scenario,
            manifest,
            addr: addr.into(),
            client,
            built: built.into_iter().map(str::to_owned).collect(),
        }
    }

    /// The step numbers a selection runs.
    pub fn select(&self, sel: &Selection) -> Result<BTreeSet<u32>, ReplayError> {
        let all: BTreeSet<u32> = self.scenario.steps.iter().map(|s| s.n).collect();
        let picked: BTreeSet<u32> = match sel {
            Selection::All => all.clone(),
            Selection::Steps(list) => {
                if let Some(bad) = list.iter().find(|n| !all.contains(n)) {
                    return Err(ReplayError(format!("step {bad} is not in the scenario")));
                }
                list.iter().copied().collect()
            }
            Selection::Unit(u) => {
                if !self.manifest.units.iter().any(|x| x == u) {
                    return Err(ReplayError(format!("unknown unit {u}")));
                }
                self.manifest
                    .steps
                    .iter()
                    .filter(|m| &m.owner == u)
                    .map(|m| m.step)
                    .collect()
            }
        };
        if picked.is_empty() {
            return Err(ReplayError("the selection holds no step".into()));
        }
        Ok(picked)
    }

    /// Runs the selection on a fresh label map (the pinned day, the synthetic labels bound).
    pub async fn run(
        &self,
        sel: &Selection,
        tokens: &dyn Tokens,
        hooks: &mut dyn Hooks,
    ) -> Result<Report, ReplayError> {
        let synthetic = u32::try_from(self.manifest.synthetic.len())
            .map_err(|_| ReplayError("too many synthetic labels".into()))?;
        let labels = Labels::new(self.manifest.pinned_day, synthetic);
        Ok(self.run_with(labels, sel, tokens, hooks).await?.0)
    }

    /// Runs the selection on `labels` the caller prepared; returns the labels at the end.
    pub async fn run_with(
        &self,
        mut labels: Labels,
        sel: &Selection,
        tokens: &dyn Tokens,
        hooks: &mut dyn Hooks,
    ) -> Result<(Report, Labels), ReplayError> {
        let selected = self.select(sel)?;
        let needed = needed_rules(self.manifest, self.scenario, &selected);
        let last = selected.iter().max().copied().unwrap_or(0);
        let mut report = Report::default();
        for step in &self.scenario.steps {
            if !selected.contains(&step.n) {
                let reason = match (sel, self.manifest.step(step.n)) {
                    (Selection::Unit(_), Some(m)) => format!("owned by {}", m.owner),
                    _ => "not in the selection".to_owned(),
                };
                report.skipped.push((step.n, reason));
            }
        }
        for label in &self.manifest.synthetic {
            if labels.uuid_of(label).is_none() {
                labels.bind_synthetic(label);
            }
        }

        let mut states: HashMap<usize, RuleState> = HashMap::new();
        let mut pending: Option<String> = None;
        for step in self.scenario.steps.iter().take_while(|s| s.n <= last) {
            let n = step.n;
            let is_selected = selected.contains(&n);
            labels.set_today(step.captured_on);

            if let Err(e) = hooks.before(n, &mut labels).await {
                pending.get_or_insert(format!("hook before step {n}: {e}"));
            }
            for t in &self.manifest.triggers {
                if (t.before_step == Some(n) || t.at_step == Some(n))
                    && let Err(e) = hooks.trigger(&t.name).await
                {
                    pending.get_or_insert(format!("trigger {} (step {n}): {e}", t.name));
                }
            }

            let mut outcome: Option<Outcome> = None;
            let mut answer: Option<Actual> = None;
            if is_selected {
                match self
                    .exchange(step, &mut labels, tokens, hooks, &mut pending, &states)
                    .await
                {
                    Ok(a) => answer = a,
                    Err(o) => outcome = Some(o),
                }
            }

            self.run_rules(
                n,
                &needed,
                &mut labels,
                tokens,
                answer.as_ref(),
                is_selected,
                &mut states,
                &mut report,
            )
            .await;

            if is_selected && outcome.is_none() {
                outcome = Some(self.judge(step, &mut labels, answer, hooks, &states).await);
            }
            if let Err(e) = hooks.after(n, &mut labels).await {
                let msg = format!("hook after step {n}: {e}");
                if is_selected {
                    // a real difference or a block stays; only a pass becomes a failure
                    if outcome.as_ref().is_none_or(Outcome::passes) {
                        outcome = Some(Outcome::Failed(msg));
                    }
                } else {
                    pending.get_or_insert(msg);
                }
            }
            if let Some(o) = outcome {
                report.steps.push((n, o));
            }
        }
        Ok((report, labels))
    }

    fn reason(&self, label: &str, n: u32, states: &HashMap<usize, RuleState>) -> String {
        let Some((i, rule)) = self
            .manifest
            .binds
            .iter()
            .enumerate()
            .find(|(_, r)| binds_label(r, label))
        else {
            return "no rule binds it".into();
        };
        match states.get(&i) {
            Some(RuleState::Failed(why)) => why.clone(),
            Some(RuleState::Bound(0)) => "optional: no row found".into(),
            _ if rule.step() > n => format!("its rule runs after step {}", rule.step()),
            _ => "its rule did not run".into(),
        }
    }

    /// Everything before the answer is judged: the hook failure, `requires`, the token, the
    /// labels, the request, the exchange. `Ok(None)` for an observe step; `Err` is the outcome.
    async fn exchange(
        &self,
        step: &Step,
        labels: &mut Labels,
        tokens: &dyn Tokens,
        hooks: &mut dyn Hooks,
        pending: &mut Option<String>,
        states: &HashMap<usize, RuleState>,
    ) -> Result<Option<Actual>, Outcome> {
        let n = step.n;
        if let Some(e) = pending.take() {
            return Err(Outcome::Failed(e));
        }
        let Some(meta) = self.manifest.step(n) else {
            return Err(Outcome::Failed(format!("step {n} has no manifest entry")));
        };
        if let Some(missing) = meta.requires.iter().find(|u| !self.built.contains(*u)) {
            return Err(Outcome::Blocked(format!("needs {missing}")));
        }
        let Some(req) = &step.request else {
            return Ok(None); // observe step: nothing to send
        };
        let token = if req.actor == "anonymous" {
            None
        } else {
            match tokens.token(&req.actor).await {
                Ok(Some(t)) => Some(t),
                Ok(None) => {
                    return Err(Outcome::Blocked(format!("no token for {}", req.actor)));
                }
                Err(e) => {
                    return Err(Outcome::Blocked(format!("token for {}: {e}", req.actor)));
                }
            }
        };
        // the labels of the request and of the expected answer, except those a rule anchored at
        // this very step binds (they are checked again once the rules have run)
        let own: BTreeSet<String> = self
            .manifest
            .binds
            .iter()
            .filter(|r| r.step() == n)
            .map(|r| rule_label(r).to_owned())
            .collect();
        let mut used = used_labels(&step.input_raw);
        used.extend(used_labels(&step.expected_raw));
        for l in used {
            let bound_here = self
                .manifest
                .binds
                .iter()
                .any(|r| r.step() == n && binds_label(r, &l))
                || own.contains(&l);
            if l.starts_with("new-") || bound_here || labels.uuid_of(&l).is_some() {
                continue;
            }
            return Err(Outcome::Blocked(format!(
                "label {{{{{l}}}}} is not bound: {}",
                self.reason(&l, n, states)
            )));
        }
        let ctx = BuildContext {
            host: &self.addr,
            token: token.as_deref(),
            slack: &self.manifest.slack,
            now: hooks.now(),
        };
        let http = match build(step, meta, labels, &ctx) {
            Ok(r) => r,
            Err(BuildError::Unbound(u)) => {
                return Err(Outcome::Blocked(format!(
                    "label {{{{{}}}}} is not bound: {}",
                    u.0,
                    self.reason(&u.0, n, states)
                )));
            }
            Err(e) => return Err(Outcome::Failed(format!("request: {e}"))),
        };
        let resp = send(&self.addr, &http, &self.client)
            .await
            .map_err(Outcome::from)?;
        Ok(Some(Actual::from(resp)))
    }

    /// The needed rules anchored at `n`, in the manifest's order.
    #[allow(clippy::too_many_arguments)]
    async fn run_rules(
        &self,
        n: u32,
        needed: &BTreeSet<usize>,
        labels: &mut Labels,
        tokens: &dyn Tokens,
        answer: Option<&Actual>,
        selected: bool,
        states: &mut HashMap<usize, RuleState>,
        report: &mut Report,
    ) {
        for (i, rule) in self.manifest.binds.iter().enumerate() {
            if rule.step() != n || !needed.contains(&i) || states.contains_key(&i) {
                continue;
            }
            let state = self
                .one_rule(rule, labels, tokens, answer, selected, states)
                .await;
            report.rules.push(RuleRun {
                label: rule_label(rule).to_owned(),
                anchor: n,
                result: match &state {
                    RuleState::Bound(0) => "optional: no row found".into(),
                    RuleState::Bound(k) => format!("bound {k}"),
                    RuleState::Seeded => "seeded".into(),
                    RuleState::Failed(why) => format!("failed: {why}"),
                },
            });
            states.insert(i, state);
        }
    }

    async fn one_rule(
        &self,
        rule: &Bind,
        labels: &mut Labels,
        tokens: &dyn Tokens,
        answer: Option<&Actual>,
        selected: bool,
        states: &HashMap<usize, RuleState>,
    ) -> RuleState {
        let seeded = match rule {
            Bind::Rows { label, .. } => label
                .split_once("{suffix}")
                .is_some_and(|(prefix, _)| labels.has_prefix(prefix)),
            _ => labels.uuid_of(rule_label(rule)).is_some(),
        };
        if seeded {
            return RuleState::Seeded;
        }
        let n = rule.step();
        match rule {
            Bind::Response { .. } => {
                if !selected {
                    return RuleState::Failed(format!("step {n} was not run"));
                }
                let Some(a) = answer else {
                    return RuleState::Failed(format!("step {n} did not answer"));
                };
                let Ok(body) = serde_json::from_slice::<Value>(&a.body) else {
                    return RuleState::Failed(format!("step {n} did not answer with JSON"));
                };
                match rule.from_response(&body, labels) {
                    Ok(k) => RuleState::Bound(k),
                    Err(e) => RuleState::Failed(e.to_string()),
                }
            }
            Bind::Find { actor, path, .. } | Bind::Rows { actor, path, .. } => {
                if matches!(rule, Bind::Rows { .. }) {
                    for (j, other) in self.manifest.binds.iter().enumerate() {
                        if is_schedule_rule(other)
                            && other.step() <= n
                            && labels.uuid_of(rule_label(other)).is_none()
                        {
                            let why = match states.get(&j) {
                                Some(RuleState::Failed(w)) => w.clone(),
                                Some(RuleState::Bound(0)) => "no row".to_owned(),
                                _ => "it did not run".to_owned(),
                            };
                            return RuleState::Failed(format!(
                                "the rule for {{{{{}}}}} did not bind: {why}",
                                rule_label(other)
                            ));
                        }
                    }
                }
                let token = match tokens.token(actor).await {
                    Ok(Some(t)) => t,
                    Ok(None) => return RuleState::Failed(format!("no token for {actor}")),
                    Err(e) => return RuleState::Failed(format!("token for {actor}: {e}")),
                };
                let target = match labels.resolve_text(path) {
                    Ok(t) => t,
                    Err(u) => {
                        return RuleState::Failed(format!(
                            "label {{{{{}}}}} is not bound: {}",
                            u.0,
                            self.reason(&u.0, n, states)
                        ));
                    }
                };
                let rows = match self.get_rows(&target, &token).await {
                    Ok(v) => v,
                    Err(e) => return RuleState::Failed(e),
                };
                match rule.learn(&rows, labels) {
                    Ok(k) => RuleState::Bound(k),
                    Err(e) => RuleState::Failed(e.to_string()),
                }
            }
        }
    }

    /// A rule's own request: a GET as the actor; a 200 JSON list or the reason it is not one.
    async fn get_rows(&self, target: &str, token: &str) -> Result<Value, String> {
        let req = HttpRequest {
            method: "GET".into(),
            target: target.to_owned(),
            headers: vec![
                ("Host".into(), self.addr.clone()),
                ("Authorization".into(), format!("Bearer {token}")),
                ("Accept-Encoding".into(), "identity".into()),
                ("Connection".into(), "close".into()),
            ],
            body: None,
        };
        let resp = send(&self.addr, &req, &self.client)
            .await
            .map_err(|e| format!("GET {target}: {e}"))?;
        if resp.status != 200 {
            return Err(format!("GET {target} answered {}", resp.status));
        }
        let v: Value = serde_json::from_slice(&resp.body)
            .map_err(|e| format!("GET {target}: not JSON ({e})"))?;
        if v.is_array() {
            Ok(v)
        } else {
            Err(format!("GET {target}: not a JSON list"))
        }
    }

    /// The comparison, once the rules have run.
    async fn judge(
        &self,
        step: &Step,
        labels: &mut Labels,
        answer: Option<Actual>,
        hooks: &mut dyn Hooks,
        states: &HashMap<usize, RuleState>,
    ) -> Outcome {
        let n = step.n;
        let Some(meta) = self.manifest.step(n) else {
            return Outcome::Failed(format!("step {n} has no manifest entry"));
        };
        for l in used_labels(&step.expected_raw) {
            if !l.starts_with("new-") && labels.uuid_of(&l).is_none() {
                return Outcome::Blocked(format!(
                    "label {{{{{l}}}}} is not bound: {}",
                    self.reason(&l, n, states)
                ));
            }
        }
        match answer {
            None => match hooks.observe(n).await {
                Some(v) => compare_observed(step, labels, &v),
                None => Outcome::Deferred(format!("no double observes step {n}")),
            },
            Some(mut actual) => {
                let spreadsheet = actual
                    .headers
                    .iter()
                    .any(|(k, v)| k == "content-type" && v.contains("spreadsheetml"));
                if step.expected.is_workbook() && actual.status == 200 && spreadsheet {
                    actual.workbook = hooks.workbook(&actual.body).await;
                }
                compare(step, meta, labels, &actual)
            }
        }
    }
}

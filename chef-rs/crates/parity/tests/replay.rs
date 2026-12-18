//! U-00b1c: the replay loop on small scripted worlds: a made-up golden folder, a made-up manifest
//! and a server that answers from a table and logs every request, with the hooks logging into
//! the same list so that the order of events can be read.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use parity::client::ClientConfig;
use parity::labels::Labels;
use parity::manifest::Manifest;
use parity::outcome::{Outcome, Report};
use parity::replay::{
    BoxFuture, Hooks, NoHooks, NoTokens, Replay, ReplayError, Selection, StaticTokens, Tokens,
};
use parity::scenario::Scenario;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

type Events = Arc<Mutex<Vec<String>>>;

/// One request the scripted server saw.
#[derive(Clone)]
struct Seen {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
}

struct Reply {
    status: u16,
    content_type: &'static str,
    body: Vec<u8>,
}

fn json_reply(status: u16, v: &Value) -> Reply {
    Reply {
        status,
        content_type: "application/json",
        body: serde_json::to_vec(v).unwrap(),
    }
}

/// A server that logs `METHOD target` into `events` and answers with `answer`.
async fn serve(
    events: Events,
    answer: impl Fn(&Seen) -> Reply + Send + Sync + 'static,
) -> (String, Arc<Mutex<Vec<Seen>>>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let log: Arc<Mutex<Vec<Seen>>> = Arc::default();
    let answer = Arc::new(answer);
    let seen_log = log.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let (events, log, answer) = (events.clone(), seen_log.clone(), answer.clone());
            tokio::spawn(async move {
                let mut got = Vec::new();
                let mut buf = [0u8; 4096];
                loop {
                    let Ok(n) = s.read(&mut buf).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    got.extend_from_slice(&buf[..n]);
                    if let Some(end) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                        let head = String::from_utf8_lossy(&got[..end]).to_string();
                        let want = head
                            .to_lowercase()
                            .lines()
                            .find_map(|l| l.strip_prefix("content-length:").map(str::to_owned))
                            .map_or(0, |v| v.trim().parse::<usize>().unwrap());
                        if got.len() >= end + 4 + want {
                            let mut lines = head.lines();
                            let first = lines.next().unwrap().to_owned();
                            let mut parts = first.split(' ');
                            let seen = Seen {
                                method: parts.next().unwrap().to_owned(),
                                target: parts.next().unwrap().to_owned(),
                                headers: lines
                                    .filter_map(|l| l.split_once(':'))
                                    .map(|(k, v)| (k.to_lowercase(), v.trim().to_owned()))
                                    .collect(),
                            };
                            events
                                .lock()
                                .unwrap()
                                .push(format!("{} {}", seen.method, seen.target));
                            log.lock().unwrap().push(seen.clone());
                            let r = answer(&seen);
                            let head = format!(
                                "HTTP/1.1 {} X\r\nContent-Type: {}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                r.status,
                                r.content_type,
                                r.body.len()
                            );
                            let _ = s.write_all(head.as_bytes()).await;
                            let _ = s.write_all(&r.body).await;
                            return;
                        }
                    }
                }
            });
        }
    });
    (addr, log)
}

/// The hooks of a test: they log into the shared list and can fail or seed on demand.
#[derive(Default)]
struct Spy {
    events: Events,
    seed_before: BTreeMap<u32, (String, String)>,
    fail_before: BTreeMap<u32, String>,
    fail_after: BTreeMap<u32, String>,
    fail_trigger: BTreeMap<String, String>,
    observed: Option<Value>,
    dump: Option<Value>,
    dump_calls: Arc<std::sync::atomic::AtomicUsize>,
    now: i64,
}

impl Hooks for Spy {
    fn before<'a>(
        &'a mut self,
        step: u32,
        labels: &'a mut Labels,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.events.lock().unwrap().push(format!("before {step}"));
            if let Some((uuid, label)) = self.seed_before.get(&step) {
                labels.bind(uuid, label);
            }
            match self.fail_before.get(&step) {
                Some(e) => Err(e.clone()),
                None => Ok(()),
            }
        })
    }

    fn after<'a>(
        &'a mut self,
        step: u32,
        _labels: &'a mut Labels,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.events.lock().unwrap().push(format!("after {step}"));
            match self.fail_after.get(&step) {
                Some(e) => Err(e.clone()),
                None => Ok(()),
            }
        })
    }

    fn trigger<'a>(&'a mut self, name: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.events.lock().unwrap().push(format!("trigger {name}"));
            match self.fail_trigger.get(name) {
                Some(e) => Err(e.clone()),
                None => Ok(()),
            }
        })
    }

    fn observe<'a>(&'a mut self, step: u32) -> BoxFuture<'a, Option<Value>> {
        Box::pin(async move {
            self.events.lock().unwrap().push(format!("observe {step}"));
            self.observed.clone()
        })
    }

    fn workbook<'a>(&'a mut self, _body: &'a [u8]) -> BoxFuture<'a, Option<Value>> {
        Box::pin(async move {
            self.dump_calls
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.dump.clone()
        })
    }

    fn now(&self) -> i64 {
        self.now
    }
}

const ADMIN: &str = "admin-token";

fn tokens() -> StaticTokens {
    StaticTokens(BTreeMap::from([("admin".to_owned(), ADMIN.to_owned())]))
}

/// A step of the made-up scenario.
struct S {
    n: u32,
    owner: &'static str,
    actor: &'static str,
    path: &'static str,
    /// The expected answer.
    expected: Value,
    requires: Vec<&'static str>,
    /// `Some` to add input keys (a body, headers, ...).
    extra: Value,
    decode: bool,
}

fn s(n: u32, owner: &'static str, actor: &'static str, path: &'static str) -> S {
    S {
        n,
        owner,
        actor,
        path,
        expected: json!({"status": 200, "contentType": "application/json", "body": {"ok": true}}),
        requires: vec![],
        extra: Value::Null,
        decode: false,
    }
}

impl S {
    fn expect(mut self, body: Value) -> S {
        self.expected = json!({"status": 200, "contentType": "application/json", "body": body});
        self
    }
    fn requires(mut self, u: &'static str) -> S {
        self.requires.push(u);
        self
    }
    fn extra(mut self, v: Value) -> S {
        self.extra = v;
        self
    }
    fn decode(mut self) -> S {
        self.decode = true;
        self
    }
}

fn write(path: &PathBuf, v: &Value) {
    std::fs::write(path, serde_json::to_string(v).unwrap()).unwrap();
}

struct World {
    sc: Scenario,
    m: Manifest,
}

fn world(tag: &str, steps: Vec<S>, binds: Vec<Value>, triggers: Vec<Value>) -> World {
    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let id = COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("parity-replay-{tag}-{}-{id}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for sub in ["capture", "DECODE", "A-01/inputs", "A-01/expected"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    let entry = |x: &S| json!({"step": x.n, "interface": "A-01", "file": format!("{:03}-x", x.n)});
    let first: Vec<Value> = steps.iter().filter(|x| !x.decode).map(entry).collect();
    let second: Vec<Value> = steps.iter().filter(|x| x.decode).map(entry).collect();
    write(
        &dir.join("capture/last-capture.json"),
        &json!({"captured_on": "2026-12-14", "steps": first}),
    );
    write(
        &dir.join("DECODE/manifest.json"),
        &json!({"captured_on": "2026-12-15", "steps": second}),
    );
    for x in &steps {
        let mut input = if x.expected.get("observe").is_some() {
            json!({"trigger": "job", "step": x.n})
        } else {
            json!({"step": x.n, "actor": x.actor, "method": "GET", "path": x.path, "body": null})
        };
        if let (Some(extra), Some(obj)) = (x.extra.as_object(), input.as_object_mut()) {
            for (k, v) in extra {
                obj.insert(k.clone(), v.clone());
            }
        }
        write(&dir.join(format!("A-01/inputs/{:03}-x.json", x.n)), &input);
        let expected = x
            .expected
            .get("observe")
            .cloned()
            .unwrap_or_else(|| x.expected.clone());
        write(
            &dir.join(format!("A-01/expected/{:03}-x.json", x.n)),
            &expected,
        );
    }
    let metas: Vec<Value> = steps
        .iter()
        .map(|x| json!({"step": x.n, "owner": x.owner, "requires": x.requires}))
        .collect();
    let (first_decode, last) = (
        steps.iter().filter(|x| x.decode).map(|x| x.n).min(),
        steps.iter().map(|x| x.n).max().unwrap(),
    );
    let mut ranges = vec![
        json!({"from": 1, "to": first_decode.map_or(last, |d| d - 1), "captured_on": "2026-12-14"}),
    ];
    if let Some(d) = first_decode {
        ranges.push(json!({"from": d, "to": last, "captured_on": "2026-12-15"}));
    }
    let manifest = json!({
        "version": 1,
        "pinned_day": "2026-12-14",
        "ranges": ranges,
        "units": ["U-A", "U-B", "U-X"],
        "masks": {},
        "synthetic": ["new-1"],
        "synthetic_steps": {"new-1": 1},
        "slack": {"secret": "s", "wrong_secret": "w", "stale_seconds": 600,
                  "timestamp": "t", "signed": "v0:{ts}:{body}", "wire_body": "w"},
        "capture": {"start_state": "x", "recurrent_job_second": 30, "monthly_report_second": 45,
                    "report_month": "x", "actors": ["anonymous", "admin"], "see": "x"},
        "discovered": [],
        "triggers": triggers,
        "steps": metas,
        "binds": binds,
    });
    World {
        sc: Scenario::load(&dir).unwrap(),
        m: serde_json::from_value(manifest).unwrap(),
    }
}

fn office_rule() -> Value {
    json!({"kind": "find", "after_step": 1, "actor": "admin", "path": "/offices",
           "where": {"city": "R"}, "label": "office:R"})
}

const U1: &str = "11111111-1111-4111-8111-111111111111";
const U2: &str = "22222222-2222-4222-8222-222222222222";

fn offices() -> Value {
    json!([{"uuid": U2, "city": "Z"}, {"uuid": U1, "city": "R"}])
}

fn events() -> Events {
    Events::default()
}

fn replay<'a>(w: &'a World, addr: &str, built: &[&'a str]) -> Replay<'a> {
    Replay::new(
        &w.sc,
        &w.m,
        addr,
        ClientConfig::default(),
        built.iter().copied(),
    )
}

async fn run(
    w: &World,
    addr: &str,
    sel: Selection,
    tokens: &dyn Tokens,
    hooks: &mut dyn Hooks,
) -> Report {
    replay(w, addr, &["U-A", "U-B"])
        .run(&sel, tokens, hooks)
        .await
        .unwrap()
}

fn outcome(r: &Report, n: u32) -> &Outcome {
    &r.steps.iter().find(|(s, _)| *s == n).unwrap().1
}

fn log_of(ev: &Events) -> Vec<String> {
    ev.lock().unwrap().clone()
}

/// The two-unit world most tests use: step 1 (U-A) is where the office rule is anchored, step 2
/// (U-B) uses its label.
fn two_units() -> World {
    world(
        "two",
        vec![
            s(1, "U-A", "anonymous", "/a"),
            s(2, "U-B", "admin", "/b/{{office:R}}"),
            s(3, "U-B", "anonymous", "/c"),
        ],
        vec![office_rule()],
        vec![],
    )
}

fn answer_two(seen: &Seen) -> Reply {
    if seen.target == "/offices" {
        json_reply(200, &offices())
    } else {
        json_reply(200, &json!({"ok": true}))
    }
}

#[tokio::test]
async fn a_unit_selection_runs_its_steps_and_lists_the_others_with_their_owner() {
    let w = two_units();
    let ev = events();
    let (addr, _) = serve(ev.clone(), answer_two).await;
    let mut spy = Spy {
        events: ev,
        ..Spy::default()
    };
    let r = run(
        &w,
        &addr,
        Selection::Unit("U-B".into()),
        &tokens(),
        &mut spy,
    )
    .await;
    assert!(r.passes(), "{}", r.summary());
    assert_eq!(
        r.steps.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
        vec![2, 3]
    );
    assert_eq!(r.skipped, vec![(1, "owned by U-A".to_owned())]);
    // a Steps selection says "not in the selection"
    let mut spy = Spy {
        events: events(),
        ..Spy::default()
    };
    let r = run(&w, &addr, Selection::Steps(vec![3]), &tokens(), &mut spy).await;
    assert_eq!(
        r.skipped,
        vec![
            (1, "not in the selection".to_owned()),
            (2, "not in the selection".to_owned())
        ]
    );
    // All skips nothing
    let mut spy = Spy {
        events: events(),
        ..Spy::default()
    };
    let r = run(&w, &addr, Selection::All, &tokens(), &mut spy).await;
    assert!(r.skipped.is_empty());
    assert_eq!(r.steps.len(), 3);
}

#[tokio::test]
async fn a_selection_that_cannot_run_is_an_error() {
    let w = two_units();
    let rp = replay(&w, "127.0.0.1:1", &[]);
    for (sel, what) in [
        (Selection::Unit("U-nope".into()), "unknown unit"),
        (Selection::Steps(vec![99]), "step 99"),
        (Selection::Steps(vec![]), "no step"),
        (Selection::Unit("U-X".into()), "no step"),
    ] {
        let e = rp.run(&sel, &NoTokens, &mut NoHooks).await.unwrap_err();
        assert!(e.0.contains(what), "{sel:?}: {e}");
    }
    let _: ReplayError = rp.select(&Selection::Steps(vec![])).unwrap_err();
}

#[tokio::test]
async fn a_rule_at_a_deferred_step_runs_at_its_position_once_and_only_when_needed() {
    let mut w = two_units();
    // a second rule at the same anchor that nothing needs, and a third step that uses the label
    // again: still one query
    w.m.binds.push(
        serde_json::from_value(json!({"kind": "find", "after_step": 1, "actor": "admin",
            "path": "/offices", "where": {"city": "Z"}, "label": "office:Z"}))
        .unwrap(),
    );
    let ev = events();
    let (addr, log) = serve(ev.clone(), answer_two).await;
    let mut spy = Spy {
        events: ev.clone(),
        ..Spy::default()
    };
    let r = run(
        &w,
        &addr,
        Selection::Unit("U-B".into()),
        &tokens(),
        &mut spy,
    )
    .await;
    assert!(r.passes(), "{}", r.summary());
    // step 1 is not run: the caller's turn, the rule's query, the caller's turn, then step 2
    assert_eq!(
        log_of(&ev),
        vec![
            "before 1",
            "GET /offices",
            "after 1",
            "before 2",
            &format!("GET /b/{U1}"),
            "after 2",
            "before 3",
            "GET /c",
            "after 3"
        ]
    );
    // the rule's request is the admin's
    let seen = log.lock().unwrap();
    assert_eq!(
        seen[0]
            .headers
            .iter()
            .find(|(k, _)| k == "authorization")
            .unwrap()
            .1,
        format!("Bearer {ADMIN}")
    );
    assert_eq!(r.rules.len(), 1, "the office:Z rule is not needed");
    assert_eq!(r.rules[0].label, "office:R");
    assert_eq!(r.rules[0].anchor, 1);
    assert_eq!(r.rules[0].result, "bound 1");
}

#[tokio::test]
async fn a_seeded_label_is_never_overwritten_and_its_rule_never_runs() {
    let w = two_units();
    let ev = events();
    let (addr, _) = serve(ev.clone(), answer_two).await;
    let seed = "33333333-3333-4333-8333-333333333333";
    let mut spy = Spy {
        events: ev.clone(),
        seed_before: BTreeMap::from([(1, (seed.to_owned(), "office:R".to_owned()))]),
        ..Spy::default()
    };
    // no admin token either: a rule that tried to run would fail
    let r = run(&w, &addr, Selection::Steps(vec![3]), &NoTokens, &mut spy).await;
    assert!(r.passes(), "{}", r.summary());
    let mut spy = Spy {
        events: ev.clone(),
        seed_before: BTreeMap::from([(1, (seed.to_owned(), "office:R".to_owned()))]),
        ..Spy::default()
    };
    let r = run(&w, &addr, Selection::Steps(vec![2]), &tokens(), &mut spy).await;
    assert!(r.passes(), "{}", r.summary());
    assert!(
        log_of(&ev).contains(&format!("GET /b/{seed}")),
        "{:?}",
        log_of(&ev)
    );
    assert!(!log_of(&ev).contains(&"GET /offices".to_owned()));
    assert_eq!(r.rules[0].result, "seeded");
}

#[tokio::test]
async fn a_response_rule_binds_before_its_own_step_is_normalised() {
    let w = world(
        "response",
        vec![s(1, "U-A", "admin", "/me").expect(json!({"uuid": "{{user:n}}", "name": "n"}))],
        vec![json!({"kind": "response", "step": 1, "field": "uuid", "label": "user:n"})],
        vec![],
    );
    let (addr, _) = serve(events(), |_| {
        json_reply(200, &json!({"uuid": U1, "name": "n"}))
    })
    .await;
    let r = run(&w, &addr, Selection::All, &tokens(), &mut NoHooks).await;
    assert!(r.passes(), "{}", r.summary());
    assert_eq!(r.rules[0].result, "bound 1");
}

#[tokio::test]
async fn the_order_inside_a_step_is_before_trigger_request_rules_after() {
    let w = world(
        "order",
        vec![
            s(1, "U-A", "anonymous", "/a"),
            s(2, "U-A", "anonymous", "/b").expect(json!({"ok": true})),
        ],
        vec![
            json!({"kind": "find", "after_step": 2, "actor": "admin", "path": "/offices",
                    "where": {"city": "R"}, "label": "office:R"}),
        ],
        vec![json!({"before_step": 2, "name": "job"})],
    );
    // a third step uses the label so that the rule is needed
    let mut w = w;
    w.sc.steps.push({
        let mut st = w.sc.steps[1].clone();
        st.n = 3;
        st.input_raw = json!({"step": 3, "actor": "anonymous", "method": "GET", "path": "/x/{{office:R}}", "body": null});
        st.request.as_mut().unwrap().path = "/x/{{office:R}}".into();
        st
    });
    w.m.steps
        .push(serde_json::from_value(json!({"step": 3, "owner": "U-A"})).unwrap());
    let ev = events();
    let (addr, _) = serve(ev.clone(), answer_two).await;
    let mut spy = Spy {
        events: ev.clone(),
        ..Spy::default()
    };
    let r = run(&w, &addr, Selection::Steps(vec![2, 3]), &tokens(), &mut spy).await;
    assert!(r.passes(), "{}", r.summary());
    assert_eq!(
        log_of(&ev)[..8],
        [
            "before 1".to_owned(),
            "after 1".to_owned(),
            "before 2".to_owned(),
            "trigger job".to_owned(),
            "GET /b".to_owned(),
            "GET /offices".to_owned(),
            "after 2".to_owned(),
            "before 3".to_owned(),
        ]
    );
}

#[tokio::test]
async fn a_failed_rule_blocks_the_steps_that_need_its_label_and_never_differs() {
    let w = two_units();
    for (what, status) in [("answered 500", 500u16), ("answered 401", 401)] {
        let (addr, log) = serve(events(), move |seen| {
            if seen.target == "/offices" {
                json_reply(status, &json!({"error": "x"}))
            } else {
                json_reply(200, &json!({"ok": true}))
            }
        })
        .await;
        let r = run(
            &w,
            &addr,
            Selection::Unit("U-B".into()),
            &tokens(),
            &mut NoHooks,
        )
        .await;
        let Outcome::Blocked(why) = outcome(&r, 2) else {
            panic!("{}", r.summary())
        };
        assert!(why.contains("label {{office:R}} is not bound"), "{why}");
        assert!(why.contains(what), "{why}");
        assert!(
            matches!(outcome(&r, 3), Outcome::Matched),
            "step 3 needs no label"
        );
        assert!(r.rules[0].result.starts_with("failed: "), "{:?}", r.rules);
        // the step itself was never sent
        assert!(
            log.lock()
                .unwrap()
                .iter()
                .all(|s| !s.target.starts_with("/b/"))
        );
    }
}

#[tokio::test]
async fn a_rule_that_cannot_run_without_a_token_says_so() {
    let w = two_units();
    let (addr, _) = serve(events(), answer_two).await;
    // the token is checked before the labels: the admin step is blocked on the token
    let r = run(
        &w,
        &addr,
        Selection::Unit("U-B".into()),
        &NoTokens,
        &mut NoHooks,
    )
    .await;
    assert_eq!(
        *outcome(&r, 2),
        Outcome::Blocked("no token for admin".into())
    );
    // a step that needs no token but a label whose rule cannot run names the reason
    let w = world(
        "notoken",
        vec![
            s(1, "U-A", "anonymous", "/a"),
            s(2, "U-B", "anonymous", "/b/{{office:R}}"),
        ],
        vec![office_rule()],
        vec![],
    );
    let r = run(
        &w,
        &addr,
        Selection::Unit("U-B".into()),
        &NoTokens,
        &mut NoHooks,
    )
    .await;
    assert_eq!(
        *outcome(&r, 2),
        Outcome::Blocked("label {{office:R}} is not bound: no token for admin".into())
    );
}

#[tokio::test]
async fn an_optional_rule_with_no_row_says_so() {
    let w = world(
        "optional",
        vec![
            s(1, "U-A", "anonymous", "/a"),
            s(2, "U-B", "anonymous", "/b/{{office:R}}"),
        ],
        vec![
            json!({"kind": "find", "after_step": 1, "actor": "admin", "path": "/offices",
                    "where": {"city": "Nowhere"}, "label": "office:R", "optional": true}),
        ],
        vec![],
    );
    let (addr, _) = serve(events(), answer_two).await;
    let r = run(
        &w,
        &addr,
        Selection::Unit("U-B".into()),
        &tokens(),
        &mut NoHooks,
    )
    .await;
    assert_eq!(
        *outcome(&r, 2),
        Outcome::Blocked("label {{office:R}} is not bound: optional: no row found".into())
    );
    assert_eq!(r.rules[0].result, "optional: no row found");
}

#[tokio::test]
async fn a_rows_rule_does_not_run_when_a_schedule_rule_failed() {
    let w = world(
        "rows",
        vec![
            s(1, "U-A", "anonymous", "/a"),
            s(2, "U-B", "anonymous", "/at/{{attendance:u:S1}}"),
        ],
        vec![
            json!({"kind": "find", "after_step": 1, "actor": "admin", "path": "/schedules",
                   "where": {"d": "x"}, "label": "schedule:S1"}),
            json!({"kind": "rows", "after_step": 1, "actor": "admin", "path": "/att",
                   "key_field": "scheduleUuid", "label": "attendance:u:{suffix}"}),
        ],
        vec![],
    );
    let (addr, log) = serve(events(), |seen| match seen.target.as_str() {
        "/schedules" => json_reply(200, &json!([])),
        "/att" => json_reply(200, &json!([{"uuid": U1, "scheduleUuid": U2}])),
        _ => json_reply(200, &json!({"ok": true})),
    })
    .await;
    let r = run(
        &w,
        &addr,
        Selection::Unit("U-B".into()),
        &tokens(),
        &mut NoHooks,
    )
    .await;
    let Outcome::Blocked(why) = outcome(&r, 2) else {
        panic!("{}", r.summary())
    };
    assert!(why.contains("attendance:u:S1"), "{why}");
    assert!(why.contains("{{schedule:S1}}"), "{why}");
    assert!(
        log.lock().unwrap().iter().all(|s| s.target != "/att"),
        "the rows were never asked: they would have been labelled with a `?`"
    );
}

#[tokio::test]
async fn a_rows_rule_labels_rows_from_the_schedule_label_when_all_rules_ran() {
    let w = world(
        "rows-ok",
        vec![
            s(1, "U-A", "anonymous", "/a"),
            s(2, "U-B", "anonymous", "/at/{{attendance:u:S1}}"),
        ],
        vec![
            json!({"kind": "find", "after_step": 1, "actor": "admin", "path": "/schedules",
                   "where": {"d": "x"}, "label": "schedule:S1"}),
            json!({"kind": "rows", "after_step": 1, "actor": "admin", "path": "/att",
                   "key_field": "scheduleUuid", "label": "attendance:u:{suffix}"}),
        ],
        vec![],
    );
    let (addr, log) = serve(events(), |seen| match seen.target.as_str() {
        "/schedules" => json_reply(200, &json!([{"uuid": U2, "d": "x"}])),
        "/att" => json_reply(200, &json!([{"uuid": U1, "scheduleUuid": U2}])),
        _ => json_reply(200, &json!({"ok": true})),
    })
    .await;
    let r = run(
        &w,
        &addr,
        Selection::Unit("U-B".into()),
        &tokens(),
        &mut NoHooks,
    )
    .await;
    assert!(r.passes(), "{}", r.summary());
    assert!(
        log.lock()
            .unwrap()
            .iter()
            .any(|s| s.target == format!("/at/{U1}"))
    );
}

#[tokio::test]
async fn a_step_that_requires_an_unbuilt_unit_is_blocked_and_sends_nothing() {
    let w = world(
        "requires",
        vec![s(1, "U-A", "anonymous", "/a").requires("U-X")],
        vec![],
        vec![],
    );
    let ev = events();
    let (addr, log) = serve(ev, answer_two).await;
    let r = run(&w, &addr, Selection::All, &tokens(), &mut NoHooks).await;
    assert_eq!(*outcome(&r, 1), Outcome::Blocked("needs U-X".into()));
    assert!(log.lock().unwrap().is_empty());
    let r = replay(&w, &addr, &["U-X"])
        .run(&Selection::All, &tokens(), &mut NoHooks)
        .await
        .unwrap();
    assert!(r.passes(), "{}", r.summary());
}

#[tokio::test]
async fn a_transport_failure_is_failed_and_leaves_the_labels_as_they_were() {
    let w = world(
        "dead",
        vec![s(1, "U-A", "anonymous", "/a").expect(json!({"uuid": "{{new-2}}"}))],
        vec![],
        vec![],
    );
    // an address nobody listens on
    let dead = {
        let l = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        l.local_addr().unwrap().to_string()
    };
    let labels = Labels::new(w.m.pinned_day, 1);
    let (r, labels) = replay(&w, &dead, &[])
        .run_with(labels, &Selection::All, &NoTokens, &mut NoHooks)
        .await
        .unwrap();
    assert!(
        matches!(outcome(&r, 1), Outcome::Failed(_)),
        "{}",
        r.summary()
    );
    assert!(labels.label_of(U1).is_none());
    assert!(labels.uuid_of("new-2").is_none());
}

#[tokio::test]
async fn a_failed_hook_fails_the_step_it_belongs_to_and_nothing_is_sent() {
    let w = two_units();
    let ev = events();
    let (addr, log) = serve(ev.clone(), answer_two).await;
    let mut spy = Spy {
        events: ev,
        fail_before: BTreeMap::from([(3, "seed failed".to_owned())]),
        fail_after: BTreeMap::from([(1, "cleanup failed".to_owned())]),
        ..Spy::default()
    };
    let r = run(&w, &addr, Selection::All, &tokens(), &mut spy).await;
    assert_eq!(
        *outcome(&r, 3),
        Outcome::Failed("hook before step 3: seed failed".into())
    );
    assert_eq!(
        *outcome(&r, 1),
        Outcome::Failed("hook after step 1: cleanup failed".into())
    );
    assert!(log.lock().unwrap().iter().all(|s| s.target != "/c"));
    // a failure at a step that is not selected reaches the first selected step after it
    let mut spy = Spy {
        events: events(),
        fail_before: BTreeMap::from([(1, "no seed".to_owned())]),
        ..Spy::default()
    };
    let r = run(&w, &addr, Selection::Steps(vec![3]), &tokens(), &mut spy).await;
    assert_eq!(
        *outcome(&r, 3),
        Outcome::Failed("hook before step 1: no seed".into())
    );
}

#[tokio::test]
async fn triggers_fire_at_their_step_whatever_the_selection() {
    let w = world(
        "trigger",
        vec![
            s(1, "U-A", "anonymous", "/a"),
            s(2, "U-A", "anonymous", "/b"),
            s(3, "U-B", "anonymous", "/c"),
        ],
        vec![],
        vec![
            json!({"before_step": 2, "name": "job"}),
            json!({"at_step": 3, "name": "report"}),
        ],
    );
    let ev = events();
    let (addr, _) = serve(ev.clone(), answer_two).await;
    let mut spy = Spy {
        events: ev.clone(),
        ..Spy::default()
    };
    let r = run(&w, &addr, Selection::Steps(vec![3]), &tokens(), &mut spy).await;
    assert!(r.passes(), "{}", r.summary());
    let log = log_of(&ev);
    let at = |e: &str| log.iter().position(|x| x == e).unwrap();
    assert!(at("before 2") < at("trigger job") && at("trigger job") < at("after 2"));
    assert!(at("trigger report") < at("GET /c"));
    // a failed trigger fails the first selected step at or after it
    let mut spy = Spy {
        events: events(),
        fail_trigger: BTreeMap::from([("job".to_owned(), "boom".to_owned())]),
        ..Spy::default()
    };
    let r = run(&w, &addr, Selection::Steps(vec![3]), &tokens(), &mut spy).await;
    assert_eq!(
        *outcome(&r, 3),
        Outcome::Failed("trigger job (step 2): boom".into())
    );
}

#[tokio::test]
async fn an_observe_step_is_deferred_without_a_double_and_judged_with_one() {
    let mut obs = s(2, "U-A", "anonymous", "");
    obs.expected = json!({"observe": {"from": "chef@x"}});
    let w = world(
        "observe",
        vec![s(1, "U-A", "anonymous", "/a"), obs],
        vec![],
        vec![],
    );
    let (addr, _) = serve(events(), answer_two).await;
    let r = run(&w, &addr, Selection::All, &tokens(), &mut NoHooks).await;
    assert!(
        matches!(outcome(&r, 2), Outcome::Deferred(_)),
        "{}",
        r.summary()
    );
    assert!(!r.passes());
    let mut spy = Spy {
        events: events(),
        observed: Some(json!({"from": "chef@x"})),
        ..Spy::default()
    };
    let r = run(&w, &addr, Selection::All, &tokens(), &mut spy).await;
    assert_eq!(*outcome(&r, 2), Outcome::Matched);
    let mut spy = Spy {
        events: events(),
        observed: Some(json!({"from": "other@x"})),
        ..Spy::default()
    };
    let r = run(&w, &addr, Selection::All, &tokens(), &mut spy).await;
    assert!(matches!(outcome(&r, 2), Outcome::Differs(_)));
}

#[tokio::test]
async fn a_workbook_answer_is_judged_with_the_callers_dump_and_deferred_without() {
    let mut wb = s(1, "U-A", "anonymous", "/w");
    wb.expected = json!({"status": 200,
        "contentType": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "body": {"base64_xlsx": "AAAA", "workbook": {"Sheet": [["a"]]}}});
    let w = world("workbook", vec![wb], vec![], vec![]);
    let (addr, _) = serve(events(), |_| Reply {
        status: 200,
        content_type: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        body: b"PK".to_vec(),
    })
    .await;
    let r = run(&w, &addr, Selection::All, &tokens(), &mut NoHooks).await;
    assert!(
        matches!(outcome(&r, 1), Outcome::Deferred(_)),
        "{}",
        r.summary()
    );
    let mut spy = Spy {
        events: events(),
        dump: Some(json!({"Sheet": [["a"]]})),
        ..Spy::default()
    };
    let r = run(&w, &addr, Selection::All, &tokens(), &mut spy).await;
    assert_eq!(*outcome(&r, 1), Outcome::Matched);
    let mut spy = Spy {
        events: events(),
        dump: Some(json!({"Sheet": [["b"]]})),
        ..Spy::default()
    };
    let r = run(&w, &addr, Selection::All, &tokens(), &mut spy).await;
    assert!(matches!(outcome(&r, 1), Outcome::Differs(_)));
}

#[tokio::test]
async fn the_slack_timestamp_comes_from_the_hooks_clock() {
    let extra = json!({
        "method": "POST",
        "headers": {"X-Slack-Request-Timestamp": "<computed>", "X-Slack-Signature": "<computed>",
                    "Content-Type": "application/x-www-form-urlencoded"},
        "rawBody": "payload={\"a\": 1}",
    });
    let mut w = world(
        "slack",
        vec![s(1, "U-A", "anonymous", "/slack").extra(extra)],
        vec![],
        vec![],
    );
    w.m.steps[0] = serde_json::from_value(
        json!({"step": 1, "owner": "U-A", "slack": "valid", "body_encoding": "slack-payload"}),
    )
    .unwrap();
    w.m.slack = serde_json::from_value(json!({
        "secret": "topsecret", "wrong_secret": "w", "stale_seconds": 600,
        "timestamp": "str(int(time.time()))", "signed": "v0:{ts}:{body}", "wire_body": "w"}))
    .unwrap();
    let (addr, log) = serve(events(), answer_two).await;
    let mut spy = Spy {
        events: events(),
        now: 1_797_249_600,
        ..Spy::default()
    };
    let r = run(&w, &addr, Selection::All, &tokens(), &mut spy).await;
    assert!(r.passes(), "{}", r.summary());
    let seen = log.lock().unwrap();
    let ts = &seen[0]
        .headers
        .iter()
        .find(|(k, _)| k == "x-slack-request-timestamp")
        .unwrap()
        .1;
    assert_eq!(ts, "1797249600");
    assert!(
        seen[0]
            .headers
            .iter()
            .any(|(k, v)| k == "x-slack-signature" && v.starts_with("v0="))
    );
}

#[tokio::test]
async fn the_walk_stops_at_the_last_selected_step() {
    let w = two_units();
    let ev = events();
    let (addr, _) = serve(ev.clone(), answer_two).await;
    let mut spy = Spy {
        events: ev.clone(),
        ..Spy::default()
    };
    let r = run(&w, &addr, Selection::Steps(vec![1]), &tokens(), &mut spy).await;
    assert!(r.passes(), "{}", r.summary());
    assert_eq!(log_of(&ev), vec!["before 1", "GET /a", "after 1"]);
}

#[tokio::test]
async fn the_synthetic_labels_are_bound_at_the_start_unless_the_caller_bound_them() {
    let w = world(
        "synthetic",
        vec![s(1, "U-A", "anonymous", "/x/{{new-1}}")],
        vec![],
        vec![],
    );
    let (addr, log) = serve(events(), answer_two).await;
    let r = run(&w, &addr, Selection::All, &tokens(), &mut NoHooks).await;
    assert!(r.passes(), "{}", r.summary());
    assert_eq!(
        log.lock().unwrap()[0].target,
        "/x/6e657700-0000-4000-8000-000000000001"
    );
    // the caller's own binding wins
    let mut labels = Labels::new(w.m.pinned_day, 1);
    labels.bind(U1, "new-1");
    let (r, _) = replay(&w, &addr, &[])
        .run_with(labels, &Selection::All, &tokens(), &mut NoHooks)
        .await
        .unwrap();
    assert!(r.passes(), "{}", r.summary());
    assert_eq!(log.lock().unwrap()[1].target, format!("/x/{U1}"));
}

#[tokio::test]
async fn dates_follow_the_capture_day_of_each_step() {
    let w = world(
        "days",
        vec![
            s(1, "U-A", "anonymous", "/d?on=D+0"),
            s(2, "U-A", "anonymous", "/d?on=D+1").decode(),
        ],
        vec![],
        vec![],
    );
    let (addr, log) = serve(events(), answer_two).await;
    let r = run(&w, &addr, Selection::All, &tokens(), &mut NoHooks).await;
    assert!(r.passes(), "{}", r.summary());
    let seen = log.lock().unwrap();
    assert_eq!(seen[0].target, "/d?on=2026-12-14");
    assert_eq!(
        seen[1].target, "/d?on=2026-12-16",
        "D+1 from the second capture day"
    );
}

#[tokio::test]
async fn a_real_difference_is_a_difference_and_names_its_field() {
    let w = two_units();
    let (addr, _) = serve(events(), |seen| {
        if seen.target == "/offices" {
            json_reply(200, &offices())
        } else {
            json_reply(200, &json!({"ok": false}))
        }
    })
    .await;
    let r = run(
        &w,
        &addr,
        Selection::Steps(vec![3]),
        &tokens(),
        &mut NoHooks,
    )
    .await;
    let Outcome::Differs(d) = outcome(&r, 3) else {
        panic!("{}", r.summary())
    };
    assert_eq!(d[0].field, "body");
    assert!(r.summary().contains("step 3"));
    assert!(!r.passes());
}

#[tokio::test]
async fn a_label_of_the_expected_answer_that_no_rule_bound_blocks_the_step() {
    // the label is in the expected body, not in the request
    let w = world(
        "expected-label",
        vec![
            s(1, "U-A", "anonymous", "/a"),
            s(2, "U-B", "anonymous", "/b").expect(json!({"office": "{{office:R}}"})),
        ],
        vec![office_rule()],
        vec![],
    );
    let (addr, log) = serve(events(), |seen| match seen.target.as_str() {
        "/offices" => json_reply(500, &json!({"error": "x"})),
        _ => json_reply(200, &json!({"office": U1})),
    })
    .await;
    let r = run(
        &w,
        &addr,
        Selection::Unit("U-B".into()),
        &tokens(),
        &mut NoHooks,
    )
    .await;
    let Outcome::Blocked(why) = outcome(&r, 2) else {
        panic!("{}", r.summary())
    };
    assert!(why.contains("label {{office:R}} is not bound"), "{why}");
    assert!(
        log.lock().unwrap().iter().all(|s| s.target != "/b"),
        "nothing was sent"
    );
}

#[tokio::test]
async fn a_response_rule_that_fails_blocks_its_own_step_after_it_was_sent() {
    let w = world(
        "own-rule",
        vec![s(1, "U-A", "admin", "/me").expect(json!({"uuid": "{{user:n}}"}))],
        vec![json!({"kind": "response", "step": 1, "field": "uuid", "label": "user:n"})],
        vec![],
    );
    // the answer has no `uuid`: the rule at the step's own anchor cannot bind
    let (addr, log) = serve(events(), |_| json_reply(200, &json!({"name": "n"}))).await;
    let r = run(&w, &addr, Selection::All, &tokens(), &mut NoHooks).await;
    let Outcome::Blocked(why) = outcome(&r, 1) else {
        panic!("{}", r.summary())
    };
    assert!(why.contains("label {{user:n}} is not bound"), "{why}");
    assert_eq!(
        log.lock().unwrap().len(),
        1,
        "the step was sent: its own rule needs the answer"
    );
}

#[tokio::test]
async fn a_response_rule_at_a_step_that_was_not_run_says_so() {
    let w = world(
        "unrun-response",
        vec![
            s(1, "U-A", "admin", "/me").expect(json!({"uuid": "{{user:n}}"})),
            s(2, "U-B", "anonymous", "/b/{{user:n}}"),
        ],
        vec![json!({"kind": "response", "step": 1, "field": "uuid", "label": "user:n"})],
        vec![],
    );
    let (addr, _) = serve(events(), answer_two).await;
    let r = run(
        &w,
        &addr,
        Selection::Unit("U-B".into()),
        &tokens(),
        &mut NoHooks,
    )
    .await;
    assert_eq!(
        *outcome(&r, 2),
        Outcome::Blocked("label {{user:n}} is not bound: step 1 was not run".into())
    );
}

#[tokio::test]
async fn the_workbook_hook_is_asked_only_for_a_spreadsheet_answer() {
    let mut wb = s(1, "U-A", "anonymous", "/w");
    wb.expected = json!({"status": 200,
        "contentType": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "body": {"base64_xlsx": "AAAA", "workbook": {"Sheet": [["a"]]}}});
    let w = world("workbook-ct", vec![wb], vec![], vec![]);
    let (addr, _) = serve(events(), |_| json_reply(200, &json!({"not": "a workbook"}))).await;
    let mut spy = Spy {
        events: events(),
        dump: Some(json!({})),
        ..Spy::default()
    };
    let calls = spy.dump_calls.clone();
    let r = run(&w, &addr, Selection::All, &tokens(), &mut spy).await;
    assert!(
        matches!(outcome(&r, 1), Outcome::Differs(_)),
        "{}",
        r.summary()
    );
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_seeded_rows_label_keeps_its_rows_rule_from_running() {
    let w = world(
        "rows-seeded",
        vec![
            s(1, "U-A", "anonymous", "/a"),
            s(2, "U-B", "anonymous", "/at/{{attendance:u:S1}}"),
        ],
        vec![
            json!({"kind": "find", "after_step": 1, "actor": "admin", "path": "/schedules",
                   "where": {"d": "x"}, "label": "schedule:S1"}),
            json!({"kind": "rows", "after_step": 1, "actor": "admin", "path": "/att",
                   "key_field": "scheduleUuid", "label": "attendance:u:{suffix}"}),
        ],
        vec![],
    );
    let (addr, log) = serve(events(), |seen| match seen.target.as_str() {
        "/schedules" => json_reply(200, &json!([{"uuid": U2, "d": "x"}])),
        "/att" => json_reply(200, &json!([{"uuid": U2, "scheduleUuid": U2}])),
        _ => json_reply(200, &json!({"ok": true})),
    })
    .await;
    let mut spy = Spy {
        events: events(),
        seed_before: BTreeMap::from([(1, (U1.to_owned(), "attendance:u:S1".to_owned()))]),
        ..Spy::default()
    };
    let r = run(
        &w,
        &addr,
        Selection::Unit("U-B".into()),
        &tokens(),
        &mut spy,
    )
    .await;
    assert!(r.passes(), "{}", r.summary());
    assert!(log.lock().unwrap().iter().all(|s| s.target != "/att"));
    assert!(
        log.lock()
            .unwrap()
            .iter()
            .any(|s| s.target == format!("/at/{U1}"))
    );
    assert!(
        r.rules
            .iter()
            .any(|x| x.label.starts_with("attendance:") && x.result == "seeded")
    );
}

#[tokio::test]
async fn a_rule_whose_answer_is_not_a_list_says_so_even_when_it_is_optional() {
    let w = world(
        "not-a-list",
        vec![
            s(1, "U-A", "anonymous", "/a"),
            s(2, "U-B", "anonymous", "/b/{{office:R}}"),
        ],
        vec![
            json!({"kind": "find", "after_step": 1, "actor": "admin", "path": "/offices",
                    "where": {"city": "R"}, "label": "office:R", "optional": true}),
        ],
        vec![],
    );
    let (addr, _) = serve(events(), |_| {
        json_reply(200, &json!({"uuid": U1, "city": "R"}))
    })
    .await;
    let r = run(
        &w,
        &addr,
        Selection::Unit("U-B".into()),
        &tokens(),
        &mut NoHooks,
    )
    .await;
    assert!(
        r.rules[0].result.contains("not a JSON list"),
        "{:?}",
        r.rules
    );
}

#[test]
fn a_template_binds_only_labels_with_a_suffix_and_a_selection_ignores_later_rules() {
    let w = world(
        "later-rule",
        vec![
            s(1, "U-A", "anonymous", "/x/{{office:R}}"),
            s(2, "U-A", "anonymous", "/a"),
        ],
        vec![
            json!({"kind": "find", "after_step": 2, "actor": "admin", "path": "/offices",
                    "where": {"city": "R"}, "label": "office:R"}),
            json!({"kind": "rows", "after_step": 2, "actor": "admin", "path": "/att",
                    "key_field": "k", "label": "attendance:u:{suffix}"}),
        ],
        vec![],
    );
    assert!(parity::replay::binds_label(
        &w.m.binds[1],
        "attendance:u:S1"
    ));
    assert!(!parity::replay::binds_label(&w.m.binds[1], "attendance:u:"));
    assert!(!parity::replay::binds_label(
        &w.m.binds[1],
        "attendance:x:S1"
    ));
    // step 1 uses a label whose rule is anchored at step 2, after it: not needed
    let sel = std::collections::BTreeSet::from([1u32]);
    assert!(parity::replay::needed_rules(&w.m, &w.sc, &sel).is_empty());
    let sel = std::collections::BTreeSet::from([1u32, 2]);
    assert_eq!(parity::replay::needed_rules(&w.m, &w.sc, &sel).len(), 1);
}

#[tokio::test]
async fn a_differing_observed_mail_does_not_advance_the_labels() {
    let mut obs = s(2, "U-A", "anonymous", "");
    obs.expected = json!({"observe": {"from": "chef@x"}});
    let w = world(
        "observe-leak",
        vec![s(1, "U-A", "anonymous", "/a"), obs],
        vec![],
        vec![],
    );
    let (addr, _) = serve(events(), answer_two).await;
    let mut spy = Spy {
        events: events(),
        observed: Some(json!({"from": "chef@x", "id": U1})),
        ..Spy::default()
    };
    let labels = Labels::new(w.m.pinned_day, 1);
    let (r, labels) = replay(&w, &addr, &[])
        .run_with(labels, &Selection::All, &tokens(), &mut spy)
        .await
        .unwrap();
    assert!(
        matches!(outcome(&r, 2), Outcome::Differs(_)),
        "{}",
        r.summary()
    );
    assert!(
        labels.label_of(U1).is_none(),
        "an unknown uuid of a differing mail got a number"
    );
}

#[tokio::test]
async fn a_failed_after_hook_keeps_a_real_difference() {
    let w = two_units();
    let (addr, _) = serve(events(), |_| json_reply(200, &json!({"ok": false}))).await;
    let mut spy = Spy {
        events: events(),
        fail_after: BTreeMap::from([(3, "late".to_owned())]),
        ..Spy::default()
    };
    let r = run(&w, &addr, Selection::Steps(vec![3]), &tokens(), &mut spy).await;
    assert!(
        matches!(outcome(&r, 3), Outcome::Differs(_)),
        "{}",
        r.summary()
    );
}

#[tokio::test]
async fn a_rule_that_uses_a_label_of_another_rule_needs_it_and_runs_after_it() {
    let w = world(
        "transitive",
        vec![
            s(1, "U-A", "anonymous", "/a"),
            s(2, "U-B", "anonymous", "/b/{{room:X}}"),
        ],
        vec![
            office_rule(),
            json!({"kind": "find", "after_step": 1, "actor": "admin",
                   "path": "/rooms/{{office:R}}", "where": {"name": "X"}, "label": "room:X"}),
        ],
        vec![],
    );
    let (addr, log) = serve(events(), |seen| match seen.target.as_str() {
        "/offices" => json_reply(200, &offices()),
        t if t == format!("/rooms/{U1}") => json_reply(200, &json!([{"uuid": U2, "name": "X"}])),
        _ => json_reply(200, &json!({"ok": true})),
    })
    .await;
    let r = run(
        &w,
        &addr,
        Selection::Unit("U-B".into()),
        &tokens(),
        &mut NoHooks,
    )
    .await;
    assert!(r.passes(), "{}", r.summary());
    assert_eq!(r.rules.len(), 2);
    let seen = log.lock().unwrap();
    assert_eq!(seen[0].target, "/offices");
    assert!(
        seen[0]
            .headers
            .iter()
            .any(|(k, v)| k == "accept-encoding" && v == "identity"),
        "a rule's own request is built like the capture's"
    );
}

struct BrokenTokens;

impl Tokens for BrokenTokens {
    fn token<'a>(&'a self, _actor: &'a str) -> BoxFuture<'a, Result<Option<String>, String>> {
        Box::pin(async { Err("keycloak is down".to_owned()) })
    }
}

#[tokio::test]
async fn a_token_error_blocks_the_step_and_says_why() {
    let w = two_units();
    let (addr, _) = serve(events(), answer_two).await;
    let r = run(
        &w,
        &addr,
        Selection::Steps(vec![2]),
        &BrokenTokens,
        &mut NoHooks,
    )
    .await;
    let Outcome::Blocked(why) = outcome(&r, 2) else {
        panic!("{}", r.summary())
    };
    assert!(why.contains("keycloak is down"), "{why}");
}

#[tokio::test]
async fn the_workbook_hook_is_not_asked_for_an_answer_that_is_not_a_200() {
    let mut wb = s(1, "U-A", "anonymous", "/w");
    wb.expected = json!({"status": 200,
        "contentType": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "body": {"base64_xlsx": "AAAA", "workbook": {"Sheet": [["a"]]}}});
    let w = world("workbook-404", vec![wb], vec![], vec![]);
    let (addr, _) = serve(events(), |_| Reply {
        status: 404,
        content_type: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        body: b"PK".to_vec(),
    })
    .await;
    let mut spy = Spy {
        events: events(),
        dump: Some(json!({})),
        ..Spy::default()
    };
    let calls = spy.dump_calls.clone();
    let r = run(&w, &addr, Selection::All, &tokens(), &mut spy).await;
    assert!(
        matches!(outcome(&r, 1), Outcome::Differs(_)),
        "{}",
        r.summary()
    );
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
}

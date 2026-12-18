//! U-00b1c: the live proof. The parity engine replays golden steps through the real app
//! (`chef::app_with_routes` with U-00c's guarded test routes) and every answer matches.
//!
//! The SPA root holds the golden's own `index.html` text (steps 199, 200 and 202 answer it). That
//! proves the routing logic serves the index; it does **not** prove that the real
//! `frontend/build` is served. The index answer's `charset` is not compared (`ServeFile` sends
//! `text/html`, the golden `text/html; charset=UTF-8`; the content type is compared by main type).

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use std::collections::BTreeSet;

use common::*;
use parity::client::ClientConfig;
use parity::labels::Labels;
use parity::manifest::Manifest;
use parity::outcome::{Outcome, Report};
use parity::replay::{BoxFuture, Hooks, NoHooks, NoTokens, Replay, Selection};
use parity::scenario::Scenario;
use parity::{golden_dir, manifest_path};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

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

/// The text of the golden's `index.html`: the same in steps 199, 200 and 202.
fn index_text(w: &World) -> String {
    let body = |n: u32| match &w.sc.step(n).unwrap().expected.body {
        Value::String(s) => s.clone(),
        other => panic!("step {n}: {other}"),
    };
    assert_eq!(body(199), body(200));
    assert_eq!(body(200), body(202));
    body(200)
}

/// The app on a port of its own, with the golden's index as the SPA root.
async fn app_addr(w: &World, tag: &str) -> String {
    let root = spa_root_with(tag, &index_text(w));
    spawn_with_routes(state(&root), guarded_routes()).await
}

const BUILT: &[&str] = &["U-00a", "U-00c", "U-00d1", "U-00d2a", "U-00d2b"];

async fn replay(w: &World, addr: &str, sel: Selection, hooks: &mut dyn Hooks) -> Report {
    Replay::new(
        &w.sc,
        &w.m,
        addr,
        ClientConfig::default(),
        BUILT.iter().copied(),
    )
    .run(&sel, &NoTokens, hooks)
    .await
    .unwrap()
}

/// Seeds the office label before step 1, the way a caller with its own state would.
struct Seed;

impl Hooks for Seed {
    fn before<'a>(
        &'a mut self,
        step: u32,
        labels: &'a mut Labels,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            if step == 1 {
                labels.bind("55555555-5555-4555-8555-555555555555", "office:Rotterdam");
            }
            Ok(())
        })
    }
}

fn outcome(r: &Report, n: u32) -> &Outcome {
    &r.steps.iter().find(|(s, _)| *s == n).unwrap().1
}

#[tokio::test]
async fn the_health_check_and_the_anonymous_steps_match() {
    let w = world();
    let addr = app_addr(&w, "live-anon").await;
    let steps: Vec<u32> = [1, 2, 7, 8, 9, 10, 11]
        .into_iter()
        .chain(122..=129)
        .collect();
    let r = replay(&w, &addr, Selection::Steps(steps.clone()), &mut NoHooks).await;
    assert!(r.passes(), "{}", r.summary());
    assert_eq!(r.steps.len(), steps.len());
    assert_eq!(
        r.counts().differs + r.counts().failed + r.counts().blocked,
        0
    );
}

#[tokio::test]
async fn the_replay_of_u_00a_matches_except_the_steps_that_need_a_token() {
    let w = world();
    let addr = app_addr(&w, "live-u00a").await;
    let r = replay(&w, &addr, Selection::Unit("U-00a".into()), &mut Seed).await;
    let c = r.counts();
    assert_eq!(
        (c.differs, c.failed, c.deferred),
        (0, 0, 0),
        "{}",
        r.summary()
    );
    assert_eq!(r.steps.len(), 16);
    assert_eq!((c.matched, c.matched_masked), (14, 0), "{}", r.summary());
    for n in [199, 202] {
        assert_eq!(
            *outcome(&r, n),
            Outcome::Blocked("no token for admin".into()),
            "step {n}"
        );
    }
    // the office rule is anchored at step 15, which U-00a does not own: the caller's seed wins
    assert_eq!(r.rules.len(), 1, "{:?}", r.rules);
    assert_eq!(
        (r.rules[0].label.as_str(), r.rules[0].anchor),
        ("office:Rotterdam", 15)
    );
    assert_eq!(r.rules[0].result, "seeded");
    assert!(
        r.skipped
            .iter()
            .all(|(_, why)| why.starts_with("owned by "))
    );
}

#[tokio::test]
async fn the_replay_of_u_00d1_matches_except_the_steps_that_need_a_token() {
    let w = world();
    let addr = app_addr(&w, "live-u00d1").await;
    let r = replay(&w, &addr, Selection::Unit("U-00d1".into()), &mut NoHooks).await;
    let c = r.counts();
    assert_eq!(
        (c.differs, c.failed, c.deferred),
        (0, 0, 0),
        "{}",
        r.summary()
    );
    assert_eq!(r.steps.len(), 18);
    assert_eq!((c.matched, c.matched_masked), (12, 0), "{}", r.summary());
    let blocked: BTreeSet<u32> = r
        .steps
        .iter()
        .filter(|(_, o)| matches!(o, Outcome::Blocked(_)))
        .map(|(n, _)| *n)
        .collect();
    assert_eq!(blocked, BTreeSet::from([174, 181, 190, 191, 192, 194]));
    for n in blocked {
        assert_eq!(
            *outcome(&r, n),
            Outcome::Blocked("no token for admin".into())
        );
    }
}

type Tamper = fn(Vec<u8>) -> Vec<u8>;

/// A proxy that forwards one request to the app and lets `tamper` change the answer's bytes.
async fn tampering_proxy(upstream: String, tamper: Tamper) -> String {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move {
        loop {
            let Ok((mut client, _)) = listener.accept().await else {
                return;
            };
            let upstream = upstream.clone();
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut buf = [0u8; 4096];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    let n = client.read(&mut buf).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    request.extend_from_slice(&buf[..n]);
                }
                let mut up = TcpStream::connect(&upstream).await.unwrap();
                up.write_all(&request).await.unwrap();
                let mut answer = Vec::new();
                up.read_to_end(&mut answer).await.unwrap();
                let _ = client.write_all(&tamper(answer)).await;
            });
        }
    });
    addr
}

fn replace(bytes: Vec<u8>, from: &str, to: &str) -> Vec<u8> {
    assert_eq!(
        from.len(),
        to.len(),
        "a same-length change keeps Content-Length true"
    );
    let text = String::from_utf8_lossy(&bytes).replacen(from, to, 1);
    assert_ne!(
        text.as_bytes(),
        bytes.as_slice(),
        "the change must apply: {from}"
    );
    text.into_bytes()
}

#[tokio::test]
async fn a_changed_status_body_or_cors_header_is_a_difference_naming_its_field() {
    let w = world();
    let upstream = app_addr(&w, "live-mut").await;
    let cases: [(u32, Tamper, &str); 3] = [
        (1, |b| replace(b, "HTTP/1.1 200", "HTTP/1.1 201"), "status"),
        (
            2,
            |b| replace(b, "Token is not valid", "Tokex is not valid"),
            "body",
        ),
        (
            122,
            |b| {
                replace(
                    b,
                    "access-control-max-age: 86400",
                    "access-control-max-age: 86401",
                )
            },
            "corsHeaders",
        ),
    ];
    for (step, tamper, field) in cases {
        let addr = tampering_proxy(upstream.clone(), tamper).await;
        let r = replay(&w, &addr, Selection::Steps(vec![step]), &mut NoHooks).await;
        let Outcome::Differs(d) = outcome(&r, step) else {
            panic!("step {step}: {}", r.summary())
        };
        assert!(
            d.iter().any(|x| x.field.starts_with(field)),
            "step {step}: {d:?}"
        );
        assert!(!r.passes());
    }
}

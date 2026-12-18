//! The Quartz cron of the jobs against the legacy's own Quartz: `jvm-oracle-cron.json` holds what
//! `quartz-2.5.2` (`CronExpression`, JVM zone Europe/Amsterdam) answers for 76 expressions: whether
//! it accepts them and the next three fire times after twelve instants, among them the DST
//! days of 2027. Made by `fixtures/jvm/oracle-cron.jsh`.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use chef::jobs::cron::{QuartzCron, Ticker};
use chrono::{DateTime, TimeZone, Utc};
use serde_json::Value;

fn at(secs: i64) -> DateTime<Utc> {
    Utc.timestamp_opt(secs, 0).unwrap()
}

fn oracle() -> Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/jvm/jvm-oracle-cron.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Forms Quartz accepts that the service refuses at start (a loud refusal, never a silent one):
/// `L-n` for the last day, ranges of `W`, day names longer than three letters, weekday ranges that
/// wrap. None is in the defaults of `application.conf`.
const REFUSED_ON_PURPOSE: [&str; 6] = [
    "0 0 10 L-2 * ?",
    "0 0 0 L-3 * ?",
    "0 0 0 1W-2W * ?",
    "0 0 0 ? * MONDAY",
    "0 0 0 ? * FRI-MON",
    "0 0 0 ? * MON-SUN",
];

/// Every difference at once: the expressions Quartz accepts and ours refuses (or the reverse), and
/// the fire times that differ.
#[test]
fn every_expression_and_fire_time_is_the_legacys() {
    let o = oracle();
    assert_eq!(o["zone"], "Europe/Amsterdam");
    let mut wrong: Vec<String> = Vec::new();
    for case in o["cases"].as_array().unwrap() {
        let expr = case["expr"].as_str().unwrap();
        let parsed = QuartzCron::parse(expr);
        if REFUSED_ON_PURPOSE.contains(&expr) {
            assert!(
                case["valid"].as_bool().unwrap(),
                "{expr}: Quartz refuses it too"
            );
            assert!(parsed.is_err(), "{expr}");
            continue;
        }
        if case["valid"].as_bool().unwrap() != parsed.is_ok() {
            wrong.push(format!(
                "{expr:?}: Quartz valid={} ours {:?}",
                case["valid"],
                parsed.as_ref().err()
            ));
            continue;
        }
        let Ok(cron) = parsed else { continue };
        for run in case["runs"].as_array().unwrap() {
            let mut from = at(run["after"].as_i64().unwrap());
            let after = from;
            let mut ours = Vec::new();
            for _ in 0..3 {
                match cron.next_after(from) {
                    Some(t) => {
                        ours.push(Value::from(t.timestamp()));
                        from = t;
                    }
                    None => {
                        ours.push(Value::Null);
                        break;
                    }
                }
            }
            if Value::Array(ours.clone()) != run["next"] {
                wrong.push(format!(
                    "{expr:?} after {after}: Quartz {} ours {ours:?}",
                    run["next"]
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn the_default_trigger_fires_on_monday_at_one_in_the_morning_amsterdam_time() {
    let cron = QuartzCron::parse("0 0 1 ? * MON").unwrap();
    // winter: 01:00 CET is 00:00 UTC; summer: 01:00 CEST is 23:00 UTC the day before
    let after = Utc.with_ymd_and_hms(2026, 12, 14, 12, 0, 0).unwrap();
    let next = cron.next_after(after).unwrap();
    assert_eq!(next, Utc.with_ymd_and_hms(2026, 12, 21, 0, 0, 0).unwrap());
    let summer = Utc.with_ymd_and_hms(2027, 7, 1, 0, 0, 0).unwrap();
    assert_eq!(
        cron.next_after(summer).unwrap(),
        Utc.with_ymd_and_hms(2027, 7, 4, 23, 0, 0).unwrap()
    );
}

#[test]
fn the_ticker_fires_once_per_fire_time_and_never_twice() {
    let cron = QuartzCron::parse("0 0 1 ? * MON").unwrap();
    let start = Utc.with_ymd_and_hms(2026, 12, 20, 23, 59, 50).unwrap(); // Sunday, 00:59:50 CET Monday - 1h
    let mut t = Ticker::new(cron, start);
    let fire = Utc.with_ymd_and_hms(2026, 12, 21, 0, 0, 0).unwrap();
    // seconds before the fire time: nothing; at it: once; after it: nothing more
    assert!(!t.tick(start + chrono::Duration::seconds(5)));
    assert!(!t.tick(fire - chrono::Duration::seconds(1)));
    assert!(t.tick(fire));
    assert!(!t.tick(fire));
    assert!(!t.tick(fire + chrono::Duration::seconds(1)));
    // the clock going back across the fire time does not repeat it
    assert!(!t.tick(fire - chrono::Duration::hours(1)));
    assert!(!t.tick(fire + chrono::Duration::hours(1)));
    // a stall over two fire times fires once, and the next is the one after the stall
    assert!(t.tick(fire + chrono::Duration::days(15)));
    assert!(!t.tick(fire + chrono::Duration::days(15) + chrono::Duration::seconds(1)));
}

#[test]
fn the_ticker_does_not_lose_a_fire_time_across_the_change_of_summer_time() {
    let cron = QuartzCron::parse("0 0 3 * * ?").unwrap();
    // the night of 2027-03-27 to 28: 03:00 CEST is 01:00 UTC on the 28th (clocks went forward)
    let mut t = Ticker::new(cron, Utc.with_ymd_and_hms(2027, 3, 27, 12, 0, 0).unwrap());
    let mut fired = Vec::new();
    let mut now = Utc.with_ymd_and_hms(2027, 3, 27, 12, 0, 0).unwrap();
    for _ in 0..(40 * 3600) {
        now += chrono::Duration::seconds(1);
        if t.tick(now) {
            fired.push(now);
        }
    }
    // 03:00 on the 28th (01:00 UTC) and 03:00 on the 29th (01:00 UTC); 40 h after 12:00Z the 27th
    // ends at 04:00Z on the 29th
    assert_eq!(
        fired,
        [
            Utc.with_ymd_and_hms(2027, 3, 28, 1, 0, 0).unwrap(),
            Utc.with_ymd_and_hms(2027, 3, 29, 1, 0, 0).unwrap()
        ]
    );
}

#[tokio::test]
async fn the_loop_fires_the_job_on_a_one_second_expression() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let fired = Arc::new(AtomicUsize::new(0));
    let seen = fired.clone();
    let cron = QuartzCron::parse("* * * ? * *").unwrap();
    let clock: Arc<dyn chef::domain::clock::Clock> = Arc::new(chef::domain::clock::AmsterdamClock);
    let task = tokio::spawn(chef::jobs::cron::run_forever(cron, clock, move || {
        let seen = seen.clone();
        async move {
            seen.fetch_add(1, Ordering::SeqCst);
        }
    }));
    // generous ceiling: the loop looks once a second
    for _ in 0..100 {
        if fired.load(Ordering::SeqCst) > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    task.abort();
    assert!(fired.load(Ordering::SeqCst) > 0, "the job never fired");
}

#[tokio::test]
async fn a_long_run_does_not_delay_the_next_look_at_the_clock() {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    let started = Arc::new(AtomicUsize::new(0));
    let seen = started.clone();
    let cron = QuartzCron::parse("* * * ? * *").unwrap();
    let clock: Arc<dyn chef::domain::clock::Clock> = Arc::new(chef::domain::clock::AmsterdamClock);
    let task = tokio::spawn(chef::jobs::cron::run_forever(cron, clock, move || {
        let seen = seen.clone();
        async move {
            seen.fetch_add(1, Ordering::SeqCst);
            // a run that outlasts several looks (Quartz allows runs to overlap)
            tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        }
    }));
    tokio::time::sleep(std::time::Duration::from_millis(4600)).await;
    task.abort();
    // one look a second, a run on its own task: three or four starts in 4.6 s
    assert!(
        started.load(Ordering::SeqCst) >= 3,
        "{}",
        started.load(Ordering::SeqCst)
    );
}

#[test]
fn an_instant_at_the_end_of_time_has_no_next_fire_time_and_does_not_panic() {
    let cron = QuartzCron::parse("0 0 1 ? * MON").unwrap();
    assert_eq!(cron.next_after(DateTime::<Utc>::MAX_UTC), None);
    // impossible dates and past years: none, without looping for ever
    for expr in ["0 0 0 30 2 ?", "0 0 0 31 4 ?", "0 0 0 * * ? 1999"] {
        let c = QuartzCron::parse(expr).unwrap();
        assert_eq!(c.next_after(at(1_797_249_600)), None, "{expr}");
    }
}

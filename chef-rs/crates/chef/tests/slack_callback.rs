//! U-09: the Slack callback and the texts, against the legacy's own code (`fixtures/jvm/
//! oracle-slack.jsh`: `isValidSlackSignature`, Ktor's `parseUrlEncodedParameters`, Jackson's
//! `readValue<SlackInteractionPayload>`, `SlackMessages`), then end to end through the real app:
//! what the replay of golden steps 83-91 does not reach.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

mod common;

use chef::domain::slack::{
    SALUTATION, attachments_json, day_of_week, error_response, going_response, not_going_response,
    reply,
};
use chef::http::slack::{parse_decision, payload_param, read_payload, signature_valid};
use chrono::NaiveDate;
use common::*;
use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

fn oracle() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/jvm/jvm-oracle-slack.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn opt(v: &Value) -> Option<&str> {
    v.as_str()
}

#[test]
fn the_signature_check_is_the_legacys_for_every_oracle_case() {
    let o = oracle();
    let cases = o["signature"].as_array().unwrap();
    assert_eq!(cases.len(), 136);
    let mut valid = 0;
    for c in cases {
        let got = signature_valid(
            c["secret"].as_str().unwrap(),
            opt(&c["timestamp"]),
            c["body"].as_str().unwrap(),
            opt(&c["signature"]),
            c["now"].as_i64().unwrap(),
        );
        assert_eq!(got, c["valid"].as_bool().unwrap(), "{c}");
        valid += usize::from(got);
    }
    // the oracle is not vacuous: some are valid, most are not
    assert!((10..cases.len() / 2).contains(&valid), "{valid}");
}

#[test]
fn the_payload_parameter_is_what_ktors_form_parser_gives() {
    let o = oracle();
    let cases = o["forms"].as_array().unwrap();
    assert_eq!(cases.len(), 42);
    for c in cases {
        let body = c["body"].as_str().unwrap();
        let got = payload_param(body);
        if c.get("error").is_some() {
            assert!(got.is_err(), "{body:?}");
        } else {
            assert_eq!(got.unwrap().as_deref(), opt(&c["payload"]), "{body:?}");
        }
    }
}

#[test]
fn the_payload_json_is_read_as_jackson_with_the_kotlin_module_reads_it() {
    let o = oracle();
    let cases = o["payloads"].as_array().unwrap();
    assert_eq!(cases.len(), 63);
    for c in cases {
        let raw = c["payload"].as_str().unwrap();
        let got = read_payload(raw);
        if c.get("error").is_some() {
            assert!(got.is_err(), "{raw:?}");
            continue;
        }
        // accepted difference: the shared JSON reader stops at nesting depth 64 (`http/json.rs`),
        // Jackson at 1000; an ignored field nested 70 deep is read by the legacy
        if raw.starts_with(r#"{"a":{"a":"#) {
            assert!(got.is_err(), "the depth limit of the shared reader");
            continue;
        }
        // a lone surrogate cannot be held by a Rust string: the oracle shows `?`
        if raw.contains("\\ud800") {
            assert!(got.is_ok());
            continue;
        }
        let (callback_id, actions) = got.unwrap_or_else(|_| panic!("{raw:?}"));
        assert_eq!(callback_id.as_deref(), opt(&c["callback_id"]), "{raw:?}");
        let want = c["actions"].as_array().unwrap();
        assert_eq!(actions.len(), want.len(), "{raw:?}");
        for (a, w) in actions.iter().zip(want) {
            match (a, w) {
                (None, Value::Null) => {}
                (Some((n, v)), Value::Array(p)) => {
                    assert_eq!(
                        (n.as_deref(), v.as_deref()),
                        (opt(&p[0]), opt(&p[1])),
                        "{raw:?}"
                    );
                }
                _ => panic!("{raw:?}: {a:?} {w}"),
            }
        }
    }
}

#[test]
fn the_texts_are_the_legacys_for_every_oracle_case() {
    let o = oracle();
    let m = &o["messages"];
    let url = "https://lunch.lunatech.nl";
    assert_eq!(m["salutation"], SALUTATION);
    assert_eq!(m["not_going"], not_going_response(url));
    assert_eq!(m["error"], error_response(url));
    assert_eq!(m["going"], going_response("Rotterdam", "Monday", url));
    assert_eq!(m["going_odd"], going_response("\"O\"\n", "\u{e9}", "u\"rl"));
    for d in m["days"].as_array().unwrap() {
        let date = NaiveDate::parse_from_str(d["date"].as_str().unwrap(), "%Y-%m-%d").unwrap();
        assert_eq!(d["day"], day_of_week(date), "{d}");
    }
    let uuid = Uuid::parse_str("11111111-2222-3333-4444-555555555555").unwrap();
    let atts = m["attachments"].as_array().unwrap();
    assert_eq!(atts.len(), 32);
    for a in atts {
        let date = NaiveDate::parse_from_str(a["date"].as_str().unwrap(), "%Y-%m-%d").unwrap();
        let got = attachments_json(
            uuid,
            date,
            a["office"].as_str().unwrap(),
            a["menu"].as_str().unwrap(),
        );
        assert_eq!(got, a["json"].as_str().unwrap(), "{a}");
    }
}

#[test]
fn lower_casing_is_javas_for_the_emails_that_matter_and_the_ones_that_do_not() {
    // `lowercase()` (Locale.ROOT) in the sync and the matching: final sigma, U+0130, sharp s
    let o = oracle();
    let cases = o["lowercase"].as_array().unwrap();
    assert_eq!(cases.len(), 14);
    for c in cases {
        let input = c["in"].as_str().unwrap();
        assert_eq!(
            input.to_lowercase(),
            c["out"].as_str().unwrap(),
            "{input:?}"
        );
    }
}

#[test]
fn the_decision_value_is_split_at_every_underscore() {
    let id = "11111111-2222-3333-4444-555555555555";
    let u = Uuid::parse_str(id).unwrap();
    assert_eq!(parse_decision(&format!("{id}_true")), Some((u, true)));
    assert_eq!(parse_decision(&format!("{id}_false")), Some((u, false)));
    for bad in [
        format!("{id}_"),
        format!("{id}_TRUE"),
        format!("{id}_True"),
        format!("{id}_yes"),
        format!("{id}_true_"),
        format!("{id}__true"),
        format!("_{id}_true"),
        id.to_string(),
        "_true".to_owned(),
        "x_true".to_owned(),
        String::new(),
        "_".to_owned(),
    ] {
        assert_eq!(parse_decision(&bad), None, "{bad:?}");
    }
    // `UUID.fromString` is lenient: shorter segments are padded
    assert!(parse_decision("1-1-1-1-1_true").is_some());
}

#[test]
fn the_reply_cuts_the_callback_id_at_its_last_underscore() {
    let url = "u";
    assert_eq!(
        reply(true, Some("Rotterdam_Some_Office_Friday"), url),
        going_response("Rotterdam_Some_Office", "Friday", url)
    );
    assert_eq!(reply(true, Some("_"), url), going_response("", "", url));
    assert_eq!(reply(true, Some("NoUnderscore"), url), error_response(url));
    assert_eq!(reply(true, None, url), error_response(url));
    assert_eq!(reply(false, None, url), not_going_response(url));
    assert_eq!(reply(false, Some("A_B"), url), not_going_response(url));
}

// ---- end to end

fn id(n: u128) -> Uuid {
    uuid_in(0xa000, n)
}

/// What the harness sends: the capture's secret signs `v0:<ts>:<body>`, `ts` the service's clock.
fn signed(body: &str, ts: &str, secret: &str) -> Vec<(String, String)> {
    use hmac::{Hmac, KeyInit, Mac};
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(secret.as_bytes()).unwrap();
    mac.update(format!("v0:{ts}:{body}").as_bytes());
    let sig: String = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    vec![
        ("X-Slack-Request-Timestamp".into(), ts.into()),
        ("X-Slack-Signature".into(), format!("v0={sig}")),
        (
            "Content-Type".into(),
            "application/x-www-form-urlencoded".into(),
        ),
    ]
}

async fn post(t: &Running, body: &str, headers: &[(String, String)]) -> HttpAnswer {
    http_call_with_headers(&t.addr, "POST", "/slack", headers, body.as_bytes()).await
}

fn now_secs(t: &Running) -> String {
    t.clock.instant().unwrap().timestamp().to_string()
}

const SECRET: &str = "golden-capture-signing-secret";

fn click(callback: &str, value: &str) -> String {
    let json = format!(
        "{{\"callback_id\":\"{callback}\",\"actions\":[{{\"name\":\"decision\",\"value\":\"{value}\"}}]}}"
    );
    format!("payload={}", parity::slack::quote(&json))
}

async fn attendance(pool: &PgPool, user: Uuid, yes: Option<bool>, deleted: bool) -> Uuid {
    seed_office(pool, id(1), "O").await;
    seed_menu(pool, id(2)).await;
    seed_person(pool, user).await;
    sqlx::query("INSERT INTO schedules (uuid, menu_uuid, date, office_uuid, is_deleted) VALUES ($1, $2, '2026-12-20', $3, false)")
        .bind(id(3)).bind(id(2)).bind(id(1)).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO attendances (uuid, schedule_uuid, user_uuid, is_attending, is_deleted) VALUES ($1, $2, $3, $4, $5)")
        .bind(id(4)).bind(id(3)).bind(user).bind(yes).bind(deleted).execute(pool).await.unwrap();
    id(4)
}

async fn answer(pool: &PgPool) -> Option<bool> {
    sqlx::query_scalar("SELECT is_attending FROM attendances WHERE uuid = $1")
        .bind(id(4))
        .fetch_one(pool)
        .await
        .unwrap()
}

#[sqlx::test(migrations = false)]
async fn a_click_answers_the_attendance_even_when_the_reply_is_the_error_text(pool: PgPool) {
    let t = running(pool, "slack-e2e").await;
    let a = attendance(&t.pool, id(5), None, false).await;
    let url = "https://lunch.lunatech.nl";
    let go = |cb: &str, v: &str| {
        let body = click(cb, v);
        let h = signed(&body, &now_secs(&t), SECRET);
        (body, h)
    };
    // yes, with a callback id without an underscore: the row changes AND the reply is the error text
    let (b, h) = go("NoUnderscore", &format!("{a}_true"));
    let r = post(&t, &b, &h).await;
    assert_eq!(
        (r.status, r.body.as_str()),
        (200, error_response(url).as_str())
    );
    assert_eq!(r.content_type.as_deref(), Some("text/plain; charset=UTF-8"));
    assert_eq!(answer(&t.pool).await, Some(true));
    // an unknown value changes nothing
    let (b, h) = go("A_B", &format!("{a}_maybe"));
    assert_eq!(post(&t, &b, &h).await.body, error_response(url));
    // an attendance answered twice: the last answer stands
    let (b, h) = go("A_B", &format!("{a}_false"));
    assert_eq!(post(&t, &b, &h).await.body, not_going_response(url));
    assert_eq!(answer(&t.pool).await, Some(false));
    let (b, h) = go("Amsterdam_Monday", &format!("{a}_true"));
    assert_eq!(
        post(&t, &b, &h).await.body,
        going_response("Amsterdam", "Monday", url)
    );
    // a deleted attendance is updated as well (no filter, U-06's function)
    sqlx::query("UPDATE attendances SET is_deleted = true")
        .execute(&t.pool)
        .await
        .unwrap();
    let (b, h) = go("A_B", &format!("{a}_false"));
    assert_eq!(post(&t, &b, &h).await.body, not_going_response(url));
    assert_eq!(answer(&t.pool).await, Some(false));
}

#[sqlx::test(migrations = false)]
async fn every_failure_before_the_signature_is_a_401_without_a_body_and_after_it_a_200_text(
    pool: PgPool,
) {
    let t = running(pool, "slack-401").await;
    let a = attendance(&t.pool, id(5), None, false).await;
    let url = "https://lunch.lunatech.nl";
    let body = click("A_B", &format!("{a}_true"));
    let ts = now_secs(&t);
    // no headers, a wrong secret, a stale timestamp, a body changed after signing
    for h in [
        vec![],
        signed(&body, &ts, "wrong"),
        signed(
            &body,
            &(t.clock.instant().unwrap().timestamp() - 301).to_string(),
            SECRET,
        ),
        signed(&format!("{body}x"), &ts, SECRET),
    ] {
        let r = post(&t, &body, &h).await;
        assert_eq!(r.status, 401);
        assert!(r.body.is_empty() && r.content_type.is_none(), "{r:?}");
    }
    assert_eq!(answer(&t.pool).await, None, "nothing was updated");
    // 300 seconds is still fresh
    let h = signed(
        &body,
        &(t.clock.instant().unwrap().timestamp() - 300).to_string(),
        SECRET,
    );
    assert_eq!(post(&t, &body, &h).await.status, 200);
    // properly signed but unusable: every shape is the same 200 text
    for bad in [
        "foo=bar".to_owned(),
        String::new(),
        "payload=%zz".to_owned(),
        "payload=not-json".to_owned(),
        format!("payload={}", parity::slack::quote(r#"{"actions":null}"#)),
        format!(
            "payload={}",
            parity::slack::quote(r#"{"actions":[null,{"name":"decision","value":"x"}]}"#)
        ),
        click("A_B", &a.to_string()),
    ] {
        let h = signed(&bad, &ts, SECRET);
        let r = post(&t, &bad, &h).await;
        assert_eq!(
            (r.status, r.body.as_str()),
            (200, error_response(url).as_str()),
            "{bad:?}"
        );
    }
    // a null element AFTER the decision is never reached
    let ok = format!(
        "payload={}",
        parity::slack::quote(&format!(
            r#"{{"callback_id":"A_B","actions":[{{"name":"decision","value":"{a}_false"}},null]}}"#
        ))
    );
    let h = signed(&ok, &ts, SECRET);
    assert_eq!(post(&t, &ok, &h).await.body, not_going_response(url));
}

#[sqlx::test(migrations = false)]
async fn a_database_failure_is_the_error_text_and_the_route_never_asks_for_a_login(pool: PgPool) {
    let t = running(pool, "slack-db").await;
    let a = attendance(&t.pool, id(5), None, false).await;
    sqlx::query("ALTER TABLE attendances RENAME TO attendances_away")
        .execute(&t.pool)
        .await
        .unwrap();
    let body = click("A_B", &format!("{a}_true"));
    let h = signed(&body, &now_secs(&t), SECRET);
    let r = post(&t, &body, &h).await;
    assert_eq!(
        (r.status, r.body.as_str()),
        (200, error_response("https://lunch.lunatech.nl").as_str())
    );
}

#[test]
fn an_empty_secret_never_validates_even_a_signature_made_with_the_empty_key() {
    use hmac::{Hmac, KeyInit, Mac};
    let mut mac = Hmac::<sha2::Sha256>::new_from_slice(b"").unwrap();
    mac.update(b"v0:1800000000:payload=x");
    let hex: String = mac
        .finalize()
        .into_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let sig = format!("v0={hex}");
    assert!(!signature_valid(
        "",
        Some("1800000000"),
        "payload=x",
        Some(&sig),
        1_800_000_000
    ));
}

#[sqlx::test(migrations = false)]
async fn odd_headers_are_a_401_like_missing_ones(pool: PgPool) {
    let t = running(pool, "slack-headers").await;
    let a = attendance(&t.pool, id(5), None, false).await;
    let body = click("A_B", &format!("{a}_true"));
    let ts = now_secs(&t);
    let good = signed(&body, &ts, SECRET);
    let with = |name: &str, value: &str| -> Vec<(String, String)> {
        let mut h: Vec<_> = good.iter().filter(|(k, _)| k != name).cloned().collect();
        h.push((name.to_owned(), value.to_owned()));
        h
    };
    // a signature with a non-ASCII char, a non-numeric timestamp (trailing white space of a header
    // value is the HTTP layer's, on both sides)
    for h in [
        with("X-Slack-Signature", "v0=\u{e9}"),
        with("X-Slack-Request-Timestamp", "soon"),
    ] {
        let r = post(&t, &body, &h).await;
        assert_eq!(r.status, 401, "{h:?}");
    }
    // the first of two timestamp headers is the one read (the second, good one, is not)
    let mut dup = vec![("X-Slack-Request-Timestamp".to_owned(), "soon".to_owned())];
    dup.extend(good.clone());
    assert_eq!(post(&t, &body, &dup).await.status, 401);
    assert_eq!(post(&t, &body, &good).await.status, 200);
    assert_eq!(answer(&t.pool).await, Some(true));
}

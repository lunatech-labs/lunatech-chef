//! U-09: the Slack client against the legacy's own `SlackApiClient` (`fixtures/jvm/
//! oracle-slack-client.jsh`: the real Ktor client against a small HTTP server): what it sends and
//! how it reads 58 kinds of answers. The Rust `SlackClient` runs against the harness's fake Slack.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use chef::domain::slack::{SlackApi, SlackUser};
use chef::integrations::slack::SlackClient;
use parity::doubles::slack::{Answer, FakeSlack};
use serde_json::Value;

fn oracle() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/jvm/jvm-oracle-slack-client.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

async fn fake() -> (FakeSlack, SlackClient) {
    let slack = FakeSlack::start().await.unwrap();
    let client = SlackClient::new("xoxp-test", &slack.base_url).unwrap();
    (slack, client)
}

fn users_of(v: &Value) -> Vec<SlackUser> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|u| SlackUser {
            id: u[0].as_str().unwrap().to_owned(),
            deleted: u[1].as_bool().unwrap(),
            email: u[2].as_str().map(str::to_owned),
        })
        .collect()
}

#[tokio::test]
async fn users_list_reads_every_answer_as_the_legacy_does() {
    let o = oracle();
    let (slack, client) = fake().await;
    let cases = o["users_list"].as_array().unwrap();
    assert_eq!(cases.len(), 31);
    for c in cases {
        let answer = c["answer"].as_str().unwrap();
        slack.answer("users.list", answer);
        let got = client.users_list().await;
        if c.get("error").is_some() {
            assert!(got.is_err(), "{answer:?}: {got:?}");
        } else {
            assert_eq!(got.unwrap(), users_of(&c["users"]), "{answer:?}");
        }
    }
}

#[tokio::test]
async fn open_conversation_reads_every_answer_as_the_legacy_does() {
    let o = oracle();
    let (slack, client) = fake().await;
    let cases = o["open_conversation"].as_array().unwrap();
    assert_eq!(cases.len(), 14);
    for c in cases {
        let answer = c["answer"].as_str().unwrap();
        slack.answer("conversations.open", answer);
        let got = client.open_conversation("U1").await;
        if c.get("error").is_some() {
            assert!(got.is_err(), "{answer:?}: {got:?}");
        } else {
            assert_eq!(got.unwrap().as_deref(), c["channel"].as_str(), "{answer:?}");
        }
    }
}

#[tokio::test]
async fn post_message_reads_every_answer_as_the_legacy_does() {
    let o = oracle();
    let (slack, client) = fake().await;
    let cases = o["post_message"].as_array().unwrap();
    assert_eq!(cases.len(), 13);
    for c in cases {
        let answer = c["answer"].as_str().unwrap();
        slack.answer("chat.postMessage", answer);
        let got = client.post_message("D1", "hi", "[]").await;
        if c.get("error").is_some() {
            assert!(got.is_err(), "{answer:?}: {got:?}");
        } else {
            assert_eq!(got.unwrap(), c["ok"].as_bool().unwrap(), "{answer:?}");
        }
    }
}

#[tokio::test]
async fn the_requests_are_the_legacys_form_posts_with_a_bearer_token() {
    let o = oracle();
    let (slack, client) = fake().await;
    slack.answer("users.list", r#"{"ok":true}"#);
    slack.answer("conversations.open", r#"{"ok":true}"#);
    slack.answer("chat.postMessage", r#"{"ok":true}"#);
    client.users_list().await.unwrap();
    client.open_conversation("U1 \u{e9}&x").await.unwrap();
    client
        .post_message("D1", "hi there & more", "[{\"text\":\"x\"}]")
        .await
        .unwrap();
    // `*` is `%2A`, `~` stays, `!'()` are escaped: Ktor's `encodeURLParameter`, not `URLEncoder`'s
    client
        .post_message(
            "D\u{e9}",
            "a*b~c!d'e(f)g \u{e9} \u{1F600} \n\t%+&=",
            "[{\"text\":\"*Day*: x\"}]",
        )
        .await
        .unwrap();
    let calls = slack.calls();
    assert_eq!(calls.len(), 4);
    assert_eq!(
        calls[3].body,
        o["request_post_special"]["body"].as_str().unwrap()
    );
    for (call, key) in calls
        .iter()
        .zip(["request_users_list", "request_open", "request_post"])
    {
        let want = &o[key];
        assert_eq!(format!("/{}", call.method), want["path"].as_str().unwrap());
        assert_eq!(
            call.authorization.as_deref(),
            want["authorization"].as_str()
        );
        assert_eq!(call.content_type.as_deref(), want["contentType"].as_str());
        // the form as it went on the wire: the same bytes
        assert_eq!(call.body, want["body"].as_str().unwrap(), "{key}");
    }
    // the fields, decoded (the wire form is compared by the oracle's raw body below)
    assert!(calls[0].fields.is_empty());
    assert_eq!(calls[1].field("users"), Some("U1 \u{e9}&x"));
    assert_eq!(calls[2].field("channel"), Some("D1"));
    assert_eq!(calls[2].field("text"), Some("hi there & more"));
    assert_eq!(calls[2].field("attachments"), Some("[{\"text\":\"x\"}]"));
}

#[tokio::test]
async fn the_body_is_read_whatever_the_status_and_a_dead_server_is_an_exception() {
    let (slack, client) = fake().await;
    slack.script(
        "chat.postMessage",
        vec![
            Answer::Body(500, r#"{"ok":true}"#.into()),
            Answer::Body(429, r#"{"ok":false}"#.into()),
            // no redirect is followed and the body of a 3xx is read (Ktor does not redirect a POST)
            Answer::Body(302, r#"{"ok":true}"#.into()),
            Answer::Drop,
        ],
    );
    assert!(client.post_message("D", "t", "[]").await.unwrap());
    assert!(!client.post_message("D", "t", "[]").await.unwrap());
    assert!(client.post_message("D", "t", "[]").await.unwrap());
    assert!(client.post_message("D", "t", "[]").await.is_err());
    // nobody listens
    let port = {
        let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        l.local_addr().unwrap().port()
    };
    let dead = SlackClient::new("t", &format!("http://127.0.0.1:{port}")).unwrap();
    assert!(dead.users_list().await.is_err());
}

//! U-08: the monthly mail, against the legacy's own mailer (`fixtures/jvm/oracle-mail.jsh`, which
//! ran simple-java-mail on the legacy install against a recording server): how `EMAIL_RECIPIENTS`
//! is read for 105 strings, and what the SMTP session looks like (no STARTTLS offered: plain and
//! `AUTH LOGIN`; STARTTLS offered and refused: the send fails). The real `SmtpMailer` is run
//! against a recording server of the same shape.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use std::sync::{Arc, Mutex};

use chef::domain::mail::{Mail, MailSettings, Mailer, monthly_report_mail, parse_recipients};
use chef::domain::report::previous_month;
use chef::integrations::mail::SmtpMailer;
use chrono::NaiveDate;
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

fn oracle() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/jvm/jvm-oracle-mail.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The bare address of an oracle line `RCPT TO:<a@x.y>`.
const REFUSED_BY_LETTRE: &str = "a.\"b\".c@x.y";

fn rcpt_address(line: &str) -> &str {
    line.strip_prefix("RCPT TO:<")
        .and_then(|l| l.strip_suffix('>'))
        .unwrap()
}

#[test]
fn recipients_are_read_as_the_legacys_mailer_reads_them_for_every_oracle_string() {
    let o = oracle();
    let cases = o["recipients"].as_array().unwrap();
    assert_eq!(cases.len(), 105);
    for c in cases {
        let to = c["to"].as_str().unwrap();
        let got = parse_recipients(to);
        if c["sent"].as_bool().unwrap() && !to.is_ascii() {
            // the oracle's server read the UTF-8 wire as Latin-1: only the verdict is compared
            assert!(got.is_ok(), "{to:?}");
        } else if c["sent"].as_bool().unwrap() {
            let want: Vec<&str> = c["rcpt"]
                .as_array()
                .unwrap()
                .iter()
                .map(|l| rcpt_address(l.as_str().unwrap()))
                .collect();
            assert_eq!(got.as_deref().ok(), Some(&want_owned(&want)[..]), "{to:?}");
        } else {
            // `Class: message`: the message is what the job logs
            let want = c["root"].as_str().unwrap();
            let want = want.split_once(": ").map_or(want, |(_, m)| m).trim_end();
            assert_eq!(got.unwrap_err().0, want, "{to:?}");
        }
    }
}

fn want_owned(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn the_previous_month_is_the_one_before_today_with_its_english_name() {
    let day = |y, m, d| NaiveDate::from_ymd_opt(y, m, d).unwrap();
    let names = [
        "JANUARY",
        "FEBRUARY",
        "MARCH",
        "APRIL",
        "MAY",
        "JUNE",
        "JULY",
        "AUGUST",
        "SEPTEMBER",
        "OCTOBER",
        "NOVEMBER",
        "DECEMBER",
    ];
    for m in 1..=12u32 {
        let want_m = if m == 1 { 12 } else { m - 1 };
        let want_y = if m == 1 { 2026 } else { 2027 };
        assert_eq!(
            previous_month(day(2027, m, 1)),
            Some((want_y, want_m, names[usize::try_from(want_m).unwrap() - 1])),
            "{m}"
        );
    }
    // the clamped day: 31 March, 31 May and 29 February look back to a shorter month
    assert_eq!(
        previous_month(day(2027, 3, 31)),
        Some((2027, 2, "FEBRUARY"))
    );
    assert_eq!(previous_month(day(2027, 5, 31)), Some((2027, 4, "APRIL")));
    assert_eq!(previous_month(day(2028, 2, 29)), Some((2028, 1, "JANUARY")));
    assert_eq!(
        previous_month(day(2026, 12, 14)),
        Some((2026, 11, "NOVEMBER"))
    );
    assert_eq!(previous_month(NaiveDate::MIN), None);
}

/// What the recording server does.
#[derive(Clone)]
struct Script {
    starttls: bool,
    auth: &'static str,
    auth_ok: bool,
    rcpt_reply: &'static str,
}

impl Script {
    const PLAIN: Script = Script {
        starttls: false,
        auth: "PLAIN LOGIN",
        auth_ok: true,
        rcpt_reply: "250 ok",
    };
}

struct Recorder {
    addr: String,
    sessions: Arc<Mutex<Vec<Vec<String>>>>,
    data: Arc<Mutex<Vec<String>>>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Recorder {
    fn commands(&self) -> Vec<String> {
        self.sessions
            .lock()
            .unwrap()
            .first()
            .cloned()
            .unwrap_or_default()
    }
}

async fn record(script: Script) -> Recorder {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let sessions = Arc::new(Mutex::new(Vec::new()));
    let data = Arc::new(Mutex::new(Vec::new()));
    let (s, d) = (sessions.clone(), data.clone());
    let task = tokio::spawn(async move {
        while let Ok((sock, _)) = listener.accept().await {
            let (script, s, d) = (script.clone(), s.clone(), d.clone());
            tokio::spawn(async move {
                let (r, mut w) = sock.into_split();
                let mut r = BufReader::new(r);
                let idx = {
                    let mut g = s.lock().unwrap();
                    g.push(Vec::new());
                    g.len() - 1
                };
                let log = |l: String| s.lock().unwrap()[idx].push(l);
                w.write_all(b"220 recorder ESMTP\r\n").await.unwrap();
                let (mut in_data, mut body) = (false, String::new());
                let mut line = String::new();
                loop {
                    line.clear();
                    if r.read_line(&mut line).await.unwrap_or(0) == 0 {
                        break;
                    }
                    let t = line.trim_end().to_owned();
                    if in_data {
                        if t == "." {
                            in_data = false;
                            d.lock().unwrap().push(std::mem::take(&mut body));
                            w.write_all(b"250 queued\r\n").await.unwrap();
                        } else {
                            body.push_str(&t);
                            body.push('\n');
                        }
                        continue;
                    }
                    let u = t.to_uppercase();
                    log(if u.starts_with("EHLO") {
                        "EHLO".into()
                    } else if u.starts_with("AUTH") {
                        t.chars().take(10).collect()
                    } else {
                        t.clone()
                    });
                    let reply = if u.starts_with("EHLO") {
                        let mut r = String::from("250-recorder\r\n250-8BITMIME\r\n");
                        if script.starttls {
                            r.push_str("250-STARTTLS\r\n");
                        }
                        r.push_str(&format!("250 AUTH {}\r\n", script.auth));
                        r
                    } else if u.starts_with("STARTTLS") {
                        "454 TLS not available\r\n".into()
                    } else if u == "AUTH LOGIN" {
                        w.write_all(b"334 VXNlcm5hbWU6\r\n").await.unwrap();
                        line.clear();
                        r.read_line(&mut line).await.unwrap();
                        log(line.trim_end().to_owned());
                        w.write_all(b"334 UGFzc3dvcmQ6\r\n").await.unwrap();
                        line.clear();
                        r.read_line(&mut line).await.unwrap();
                        log(line.trim_end().to_owned());
                        if script.auth_ok {
                            "235 ok\r\n"
                        } else {
                            "535 no\r\n"
                        }
                        .into()
                    } else if u.starts_with("AUTH PLAIN") {
                        if script.auth_ok {
                            "235 ok\r\n"
                        } else {
                            "535 no\r\n"
                        }
                        .into()
                    } else if u.starts_with("RCPT") {
                        format!("{}\r\n", script.rcpt_reply)
                    } else if u.starts_with("DATA") {
                        in_data = true;
                        "354 go\r\n".into()
                    } else if u.starts_with("QUIT") {
                        w.write_all(b"221 bye\r\n").await.unwrap();
                        break;
                    } else {
                        "250 ok\r\n".into()
                    };
                    w.write_all(reply.as_bytes()).await.unwrap();
                }
            });
        }
    });
    Recorder {
        addr,
        sessions,
        data,
        task,
    }
}

fn mailer(addr: &str) -> SmtpMailer {
    let (host, port) = addr.split_once(':').unwrap();
    SmtpMailer::new(host, port.parse().unwrap(), "user", "pass")
}

fn settings(to: &str) -> MailSettings {
    MailSettings {
        from: "chef@lunatech.nl".into(),
        to: to.into(),
        subject: "Lunatech chef monthly report".into(),
    }
}

fn mail(to: &str) -> Mail {
    monthly_report_mail(&settings(to), "NOVEMBER", vec![80, 75, 3, 4]).unwrap()
}

#[tokio::test]
async fn without_starttls_the_session_is_plain_with_auth_login_like_the_legacys() {
    let rec = record(Script::PLAIN).await;
    mailer(&rec.addr).send(&mail("a@x.y")).await.unwrap();
    let o = oracle();
    let want: Vec<&str> = o["transport"]["starttls_not_advertised"]["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap())
        .collect();
    assert_eq!(rec.commands(), want);
}

#[tokio::test]
async fn when_starttls_is_offered_it_is_issued_and_a_refusal_fails_the_send() {
    let rec = record(Script {
        starttls: true,
        ..Script::PLAIN
    })
    .await;
    assert!(mailer(&rec.addr).send(&mail("a@x.y")).await.is_err());
    let o = oracle();
    let want: Vec<&str> = o["transport"]["starttls_advertised_and_refused"]["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap())
        .collect();
    // the legacy drops the connection; lettre says `QUIT` first: the same, no AUTH, no mail
    let got = rec.commands();
    assert_eq!(got[..want.len()], want);
    assert!(got[want.len()..].iter().all(|c| c == "QUIT"), "{got:?}");
    assert!(
        rec.data.lock().unwrap().is_empty(),
        "nothing was sent in clear"
    );
}

#[tokio::test]
async fn login_is_preferred_and_plain_is_used_when_it_is_all_the_server_offers() {
    let rec = record(Script {
        auth: "PLAIN",
        ..Script::PLAIN
    })
    .await;
    mailer(&rec.addr).send(&mail("a@x.y")).await.unwrap();
    assert!(rec.commands().contains(&"AUTH PLAIN".to_owned()));
    let rec = record(Script {
        auth: "LOGIN",
        ..Script::PLAIN
    })
    .await;
    mailer(&rec.addr).send(&mail("a@x.y")).await.unwrap();
    assert!(rec.commands().contains(&"AUTH LOGIN".to_owned()));
}

#[tokio::test]
async fn every_failure_of_the_session_is_an_error_and_nothing_is_delivered() {
    // credentials refused
    let rec = record(Script {
        auth_ok: false,
        ..Script::PLAIN
    })
    .await;
    assert!(mailer(&rec.addr).send(&mail("a@x.y")).await.is_err());
    assert!(rec.data.lock().unwrap().is_empty());
    // a recipient refused: the whole mail fails, even with another recipient
    let rec = record(Script {
        rcpt_reply: "550 no such user",
        ..Script::PLAIN
    })
    .await;
    assert!(mailer(&rec.addr).send(&mail("a@x.y,b@x.y")).await.is_err());
    assert!(rec.data.lock().unwrap().is_empty());
    // nobody listens
    let port = {
        let l = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        l.local_addr().unwrap().port()
    };
    assert!(
        mailer(&format!("127.0.0.1:{port}"))
            .send(&mail("a@x.y"))
            .await
            .is_err()
    );
}

#[tokio::test]
async fn the_recipients_of_every_sent_oracle_case_reach_the_server_in_order_under_one_name() {
    let o = oracle();
    let mut refused: Vec<String> = Vec::new();
    for c in o["recipients"].as_array().unwrap() {
        let to = c["to"].as_str().unwrap();
        // a non-ASCII address is the accepted difference tested below
        if !c["sent"].as_bool().unwrap() || !to.is_ascii() {
            continue;
        }
        let rec = record(Script::PLAIN).await;
        if mailer(&rec.addr).send(&mail(to)).await.is_err() {
            refused.push(to.to_owned());
            continue;
        }
        let rcpt: Vec<String> = rec
            .commands()
            .into_iter()
            .filter(|l| l.starts_with("RCPT TO"))
            .collect();
        let want: Vec<String> = c["rcpt"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l.as_str().unwrap().to_owned())
            .collect();
        assert_eq!(rcpt, want, "{to:?}");
        // one `To` mailbox per recipient, each under the display name
        let data = rec.data.lock().unwrap()[0].clone();
        let header = data
            .split("\n\n")
            .next()
            .unwrap()
            .replace("\n ", " ")
            .replace("\n\t", " ");
        let to_line = header.lines().find(|l| l.starts_with("To:")).unwrap();
        assert_eq!(
            to_line.matches("Lunatech Chef Reports").count(),
            want.len(),
            "{to:?}: {to_line}"
        );
    }
    // the accepted difference: an address `lettre` cannot carry (a quoted part among dot-atoms)
    // fails the send where the legacy delivered it
    assert_eq!(refused, [REFUSED_BY_LETTRE], "{refused:?}");
}

#[tokio::test]
async fn the_message_has_the_fields_of_the_legacys() {
    let rec = record(Script::PLAIN).await;
    mailer(&rec.addr).send(&mail("a@x.y")).await.unwrap();
    // the text part is quoted-printable: soft line breaks (`=` at the end of a line) are undone
    let data = rec.data.lock().unwrap()[0].replace("=\n", "");
    assert!(data.contains("From: chef@lunatech.nl"), "{data}");
    assert!(
        data.contains("Subject: Lunatech chef monthly report"),
        "{data}"
    );
    assert!(data.contains("Content-Type: multipart/mixed"), "{data}");
    assert!(
        data.contains("To: \"Lunatech Chef Reports\" <a@x.y>"),
        "{data}"
    );
    assert!(data.contains("filename=\"report.xlsx\""), "{data}");
    // the attachment is the bytes given, as they are (7bit here: "PK" and two control bytes)
    assert!(data.contains("\nPK\u{3}\u{4}\n"), "{data:?}");
    assert!(data.contains("application/vnd.ms-excel"), "{data}");
    assert!(
        data.contains(
            "Please find the lunch planner monthly report attached, for the month of NOVEMBER"
        ),
        "{data}"
    );
}

/// An accepted difference: the legacy sends to an address with non-ASCII letters (its server
/// would have to know them); `lettre` refuses an envelope with them unless the server announces
/// SMTPUTF8, and the mail fails loudly. No recipient of `EMAIL_RECIPIENTS` is known to have any.
#[tokio::test]
async fn a_non_ascii_recipient_fails_the_send_where_the_legacy_sent() {
    // the three non-ASCII strings of the oracle: the legacy sent all of them
    for to in ["\u{fc}n\u{ef}@x.y", "\u{a0}a@x.y", "a@\u{fc}n\u{ef}.nl"] {
        let rec = record(Script::PLAIN).await;
        let m = mail(to);
        assert_eq!(m.to, [to]);
        assert!(mailer(&rec.addr).send(&m).await.is_err(), "{to:?}");
        assert!(rec.data.lock().unwrap().is_empty());
    }
}

//! U-00b2: the SMTP sink, with a raw SMTP client and mails in the shapes the service's mailer and
//! the legacy's produce.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use std::time::Duration;

use base64::Engine;
use parity::doubles::hooks::WithDoubles;
use parity::doubles::smtp::SmtpSink;
use parity::doubles::workbook::{b64decode, dump_xlsx};
use parity::replay::{Hooks, NoHooks};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};

struct Client {
    r: BufReader<OwnedReadHalf>,
    w: OwnedWriteHalf,
}

impl Client {
    async fn connect(sink: &SmtpSink) -> Client {
        let (r, w) = TcpStream::connect(&sink.addr).await.unwrap().into_split();
        let mut c = Client {
            r: BufReader::new(r),
            w,
        };
        assert!(c.read().await.starts_with("220"));
        c
    }

    /// One reply, multi-line replies joined with `\n`.
    async fn read(&mut self) -> String {
        let mut out = String::new();
        loop {
            let mut line = String::new();
            self.r.read_line(&mut line).await.unwrap();
            let line = line.trim_end().to_owned();
            let last = line.len() < 4 || line.as_bytes()[3] == b' ';
            out.push_str(&line);
            if last {
                return out;
            }
            out.push('\n');
        }
    }

    async fn cmd(&mut self, line: &str) -> String {
        self.w
            .write_all(format!("{line}\r\n").as_bytes())
            .await
            .unwrap();
        self.read().await
    }

    /// Like `send`, with the message as bytes (an 8-bit body, a headerless part).
    async fn send_bytes(&mut self, from: &str, to: &[&str], message: &[u8]) {
        assert!(
            self.cmd(&format!("MAIL FROM:<{from}>"))
                .await
                .starts_with("250")
        );
        for t in to {
            assert!(self.cmd(&format!("RCPT TO:<{t}>")).await.starts_with("250"));
        }
        assert!(self.cmd("DATA").await.starts_with("354"));
        for line in message.split(|b| *b == b'\n') {
            let mut l = if line.starts_with(b".") {
                vec![b'.']
            } else {
                vec![]
            };
            l.extend_from_slice(line);
            l.extend_from_slice(b"\r\n");
            self.w.write_all(&l).await.unwrap();
        }
        assert!(self.cmd(".").await.starts_with("250"));
    }

    /// A whole transaction: `MAIL`, `RCPT`s, `DATA` with the bytes of `message` dot-stuffed.
    async fn send(&mut self, from: &str, to: &[&str], message: &str) {
        assert!(
            self.cmd(&format!("MAIL FROM:<{from}> BODY=8BITMIME"))
                .await
                .starts_with("250")
        );
        for t in to {
            assert!(self.cmd(&format!("RCPT TO:<{t}>")).await.starts_with("250"));
        }
        assert!(self.cmd("DATA").await.starts_with("354"));
        for line in message.lines() {
            let stuffed = if line.starts_with('.') {
                format!(".{line}")
            } else {
                line.to_owned()
            };
            self.w
                .write_all(format!("{stuffed}\r\n").as_bytes())
                .await
                .unwrap();
        }
        assert!(self.cmd(".").await.starts_with("250"));
    }
}

fn real_workbook() -> Vec<u8> {
    let b64 = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/workbooks/080.b64"
    ))
    .unwrap();
    b64decode(&b64).unwrap()
}

/// base64 in 76-column lines, as mailers write it.
fn wrapped(bytes: &[u8]) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    b64.as_bytes()
        .chunks(76)
        .map(|c| std::str::from_utf8(c).unwrap())
        .collect::<Vec<_>>()
        .join("\n")
}

fn lettre_shaped(text: &str, cte: &str) -> String {
    format!(
        "From: chef@lunatech.nl\nTo: golden-capture@example.invalid\nSubject: Lunatech chef monthly report\n\
Date: Mon, 14 Dec 2026 12:00:45 +0000\nMIME-Version: 1.0\nMessage-ID: <1@x>\n\
Content-Type: multipart/mixed; boundary=\"b1\"\n\n--b1\n\
Content-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: {cte}\n\n{text}\n--b1\n\
Content-Type: application/vnd.ms-excel\nContent-Disposition: attachment; filename=\"report.xlsx\"\n\
Content-Transfer-Encoding: base64\n\n{}\n--b1--\n",
        wrapped(&real_workbook())
    )
}

const TEXT: &str =
    "Please find the lunch planner monthly report attached, for the month of NOVEMBER";

fn observed_of(sink: &SmtpSink) -> Value {
    sink.observed().unwrap()
}

#[tokio::test]
async fn a_lettre_shaped_mail_is_observed_in_the_shape_of_e01() {
    let sink = SmtpSink::start().await.unwrap();
    let mut c = Client::connect(&sink).await;
    assert!(c.cmd("EHLO client").await.contains("AUTH PLAIN LOGIN"));
    c.send(
        "chef@lunatech.nl",
        &["golden-capture@example.invalid"],
        &lettre_shaped(TEXT, "7bit"),
    )
    .await;
    let o = observed_of(&sink);
    assert_eq!(o["from"], "chef@lunatech.nl");
    assert_eq!(o["to"], json!(["golden-capture@example.invalid"]));
    assert_eq!(o["subject"], "Lunatech chef monthly report");
    assert_eq!(o["text"], TEXT);
    let a = &o["attachments"][0];
    assert_eq!(a["fileName"], "report.xlsx");
    assert_eq!(a["contentType"], "application/vnd.ms-excel");
    assert_eq!(
        a["workbook"],
        dump_xlsx(&real_workbook()).unwrap(),
        "the real report, after the trip"
    );
    assert_eq!(a["workbook"][0]["cells"]["A1"], "Week number:");
    let m = &sink.messages()[0];
    assert_eq!(
        (m.mail_from.as_str(), m.rcpt_to.clone()),
        (
            "chef@lunatech.nl",
            vec!["golden-capture@example.invalid".to_owned()]
        )
    );
}

#[tokio::test]
async fn quoted_printable_encoded_words_folded_headers_and_display_names() {
    let sink = SmtpSink::start().await.unwrap();
    let mut c = Client::connect(&sink).await;
    let msg = "From: \"Chef, The\" <chef@lunatech.nl>\n\
To: \"Lunatech Chef Reports\" <golden-capture@example.invalid>,\n other@example.invalid\n\
Subject: =?UTF-8?B?TWFhbmRlbGlqa3NlIHJhcHBvcnTDqQ==?=\n =?UTF-8?Q?_-_caf=C3=A9?=\n\
Content-Type: multipart/mixed;\n boundary=\"folded\"\n\n--folded\n\
Content-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: quoted-printable\n\n\
caf=C3=A9 and a very long line that is soft broken=\n here, 100=25 sure\n.\n..two dots\n--folded--\n";
    c.send(
        "chef@lunatech.nl",
        &["golden-capture@example.invalid", "other@example.invalid"],
        msg,
    )
    .await;
    let o = observed_of(&sink);
    assert_eq!(o["from"], "chef@lunatech.nl");
    assert_eq!(
        o["to"],
        json!(["golden-capture@example.invalid", "other@example.invalid"])
    );
    assert_eq!(o["subject"], "Maandelijkse rapporté - café");
    assert_eq!(
        o["text"],
        "café and a very long line that is soft broken here, 100% sure\n.\n..two dots"
    );
    assert_eq!(o["attachments"], json!([]));
}

#[tokio::test]
async fn a_jakarta_shaped_nested_mail_and_the_name_fallbacks() {
    let sink = SmtpSink::start().await.unwrap();
    let mut c = Client::connect(&sink).await;
    let wb = wrapped(&real_workbook());
    let msg = format!(
        "From: chef@lunatech.nl\nTo: a@x.y\nSubject: s\nMIME-Version: 1.0\n\
Content-Type: multipart/mixed; boundary=\"----=_Part_0\"\n\n------=_Part_0\n\
Content-Type: multipart/related; boundary=\"----=_Part_1\"\n\n------=_Part_1\n\
Content-Type: multipart/alternative; boundary=\"----=_Part_2\"\n\n------=_Part_2\n\
Content-Type: text/plain; charset=us-ascii\nContent-Transfer-Encoding: 7bit\n\nplain text\n\n------=_Part_2\n\
Content-Type: text/html; charset=us-ascii\n\n<p>html is not the text</p>\n------=_Part_2--\n------=_Part_1--\n\
------=_Part_0\nContent-Type: APPLICATION/VND.MS-EXCEL; name=\"fallback.xlsx\"\nContent-Transfer-Encoding: base64\n\n{wb}\n\
------=_Part_0\nContent-Type: application/octet-stream\n\
Content-Disposition: attachment; filename*=utf-8''r%C3%A9sum%C3%A9.bin\nContent-Transfer-Encoding: 7bit\n\nraw\n\
------=_Part_0--\n"
    );
    c.send("chef@lunatech.nl", &["a@x.y"], &msg).await;
    let o = observed_of(&sink);
    assert_eq!(
        o["text"], "plain text",
        "the html alternative is not the text"
    );
    let atts = o["attachments"].as_array().unwrap();
    assert_eq!(atts.len(), 2);
    assert_eq!(
        (
            atts[0]["fileName"].as_str(),
            atts[0]["contentType"].as_str()
        ),
        (Some("fallback.xlsx"), Some("application/vnd.ms-excel")),
        "name= fallback, type lower-cased, parameters stripped"
    );
    assert_eq!(atts[1]["fileName"], "résumé.bin", "RFC 2231");
}

#[tokio::test]
async fn an_iso_8859_1_body_is_read_as_latin_1() {
    let sink = SmtpSink::start().await.unwrap();
    let mut c = Client::connect(&sink).await;
    let msg = "From: a@x.y\nTo: b@x.y\nSubject: s\nContent-Type: text/plain; charset=ISO-8859-1\nContent-Transfer-Encoding: quoted-printable\n\ncaf=E9\n";
    c.send("a@x.y", &["b@x.y"], msg).await;
    assert_eq!(observed_of(&sink)["text"], "café");
}

#[tokio::test]
async fn the_three_auth_flows_are_accepted_and_the_credentials_recorded() {
    let sink = SmtpSink::start().await.unwrap();
    let enc = |s: &str| base64::engine::general_purpose::STANDARD.encode(s);
    let mut c = Client::connect(&sink).await;
    c.cmd("EHLO c").await;
    assert!(
        c.cmd(&format!("AUTH PLAIN {}", enc("\0capture\0secret")))
            .await
            .starts_with("235")
    );
    assert!(c.cmd("AUTH PLAIN").await.starts_with("334"));
    assert!(c.cmd(&enc("\0second\0pw2")).await.starts_with("235"));
    assert_eq!(c.cmd("AUTH LOGIN").await, "334 VXNlcm5hbWU6");
    assert_eq!(c.cmd(&enc("third")).await, "334 UGFzc3dvcmQ6");
    assert!(c.cmd(&enc("pw3")).await.starts_with("235"));
    assert!(c.cmd("AUTH CRAM-MD5").await.starts_with("504"));
    assert_eq!(
        sink.credentials(),
        vec![
            ("capture".to_owned(), "secret".to_owned()),
            ("second".to_owned(), "pw2".to_owned()),
            ("third".to_owned(), "pw3".to_owned()),
        ]
    );
}

#[tokio::test]
async fn two_messages_on_one_connection_and_dialogue_errors() {
    let sink = SmtpSink::start().await.unwrap();
    let mut c = Client::connect(&sink).await;
    assert!(
        c.cmd("RCPT TO:<a@x.y>").await.starts_with("503"),
        "RCPT before MAIL"
    );
    assert!(c.cmd("MAIL FROM:<a@x.y>").await.starts_with("250"));
    assert!(c.cmd("DATA").await.starts_with("503"), "DATA before RCPT");
    assert!(c.cmd("VRFY a").await.starts_with("502"), "an unknown verb");
    assert!(
        c.cmd("STARTTLS").await.starts_with("502"),
        "not advertised, not offered"
    );
    assert!(c.cmd("RSET").await.starts_with("250"));
    assert!(c.cmd("NOOP").await.starts_with("250"));
    for n in 1..=2 {
        c.send(
            "a@x.y",
            &["b@x.y"],
            &format!("From: a@x.y\nTo: b@x.y\nSubject: mail {n}\n\nbody {n}\n"),
        )
        .await;
    }
    assert!(c.cmd("QUIT").await.starts_with("221"));
    let m = sink.messages();
    assert_eq!(m.len(), 2);
    assert_eq!(m[1].parsed.as_ref().unwrap().subject, "mail 2");
    sink.clear();
    assert!(sink.messages().is_empty() && sink.credentials().is_empty());
}

#[tokio::test]
async fn a_client_that_hangs_up_mid_message_does_not_stop_the_sink() {
    let sink = SmtpSink::start().await.unwrap();
    {
        let mut c = Client::connect(&sink).await;
        c.cmd("MAIL FROM:<a@x.y>").await;
        c.cmd("RCPT TO:<b@x.y>").await;
        c.cmd("DATA").await;
        c.w.write_all(b"From: a@x.y\r\nhalf a mess").await.unwrap();
    }
    let mut c = Client::connect(&sink).await;
    c.send(
        "a@x.y",
        &["b@x.y"],
        "From: a@x.y\nTo: b@x.y\nSubject: ok\n\nfine\n",
    )
    .await;
    assert_eq!(
        sink.messages().len(),
        1,
        "the half message was never recorded"
    );
}

#[tokio::test]
async fn a_message_it_cannot_read_is_kept_and_reported() {
    let sink = SmtpSink::start().await.unwrap();
    let mut c = Client::connect(&sink).await;
    c.send(
        "a@x.y",
        &["b@x.y"],
        "To: b@x.y\nSubject: no sender\n\nbody\n",
    )
    .await;
    let m = &sink.messages()[0];
    assert!(m.parsed.is_err());
    assert!(String::from_utf8_lossy(&m.raw).contains("no sender"));
    assert!(
        observed_of(&sink)["error"]
            .as_str()
            .unwrap()
            .contains("could not be read")
    );
    c.send(
        "a@x.y",
        &["b@x.y"],
        "From: a@x.y\nContent-Type: multipart/mixed\n\nbody\n",
    )
    .await;
    assert!(
        sink.messages()[1].parsed.is_err(),
        "multipart without a boundary"
    );
}

#[tokio::test]
async fn observe_105_waits_for_the_mail_and_reports_a_missing_one_as_the_capture_did() {
    let sink = SmtpSink::start().await.unwrap();
    let mut spy = NoHooks;
    let mut hooks = WithDoubles::new(&mut spy, Some(&sink));
    hooks.mail_deadline = Duration::from_millis(100);
    // nothing arrives
    assert_eq!(
        hooks.observe(105).await,
        Some(json!({"error": "no email reached the SMTP sink"}))
    );
    // the mail arrives after observe started waiting
    let addr = sink.addr.clone();
    hooks.mail_deadline = Duration::from_secs(5);
    let late = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(150)).await;
        let (r, w) = TcpStream::connect(&addr).await.unwrap().into_split();
        let mut c = Client {
            r: BufReader::new(r),
            w,
        };
        c.read().await;
        c.send(
            "chef@lunatech.nl",
            &["golden-capture@example.invalid"],
            &lettre_shaped(TEXT, "7bit"),
        )
        .await;
    });
    let seen = hooks.observe(105).await.unwrap();
    late.await.unwrap();
    assert_eq!(seen["subject"], "Lunatech chef monthly report");
    // the monthly trigger clears the sink, other triggers do not
    hooks.trigger("recurrent-schedules").await.unwrap();
    assert_eq!(sink.messages().len(), 1);
    hooks.trigger("monthly-report").await.unwrap();
    assert!(sink.messages().is_empty());
    // another observe step is the wrapped hooks' (none: no double)
    assert_eq!(hooks.observe(7).await, None);
    // the clock is the wrapped hooks', not a pinned one
    assert!((hooks.now() - NoHooks.now()).abs() <= 1);
    // a report body that is not base64 of a workbook is an error object, not a panic
    assert!(hooks.workbook(b"garbage!!").await.unwrap()["error"].is_string());
}

#[tokio::test]
async fn the_plain_text_is_the_text_whatever_the_order_of_the_alternatives() {
    let sink = SmtpSink::start().await.unwrap();
    let mut c = Client::connect(&sink).await;
    let msg = "From: a@x.y\nTo: b@x.y\nSubject: s\nContent-Type: multipart/alternative; boundary=\"alt\"\n\n--alt\nContent-Type: text/html\n\n<p>html</p>\n--alt\nContent-Type: text/plain\n\nplain\n--alt--\n";
    c.send("a@x.y", &["b@x.y"], msg).await;
    assert_eq!(observed_of(&sink)["text"], "plain");
}

#[tokio::test]
async fn an_8bit_body_arrives_as_it_was_sent() {
    let sink = SmtpSink::start().await.unwrap();
    let mut c = Client::connect(&sink).await;
    let mut msg = b"From: a@x.y\nTo: b@x.y\nSubject: s\nContent-Type: text/plain; charset=ISO-8859-1\nContent-Transfer-Encoding: 8bit\n\ncaf".to_vec();
    msg.push(0xE9);
    msg.extend_from_slice(b"\n");
    c.send_bytes("a@x.y", &["b@x.y"], &msg).await;
    assert_eq!(observed_of(&sink)["text"], "café");
    assert!(
        sink.messages()[0]
            .raw
            .windows(4)
            .any(|w| w == [b'c', b'a', b'f', 0xE9]),
        "the raw bytes are kept"
    );
    // a raw 8-bit attachment too
    let mut att = b"From: a@x.y\nTo: b@x.y\nSubject: s\nContent-Type: multipart/mixed; boundary=\"q\"\n\n--q\nContent-Type: application/octet-stream\nContent-Disposition: attachment; filename=\"b.bin\"\nContent-Transfer-Encoding: 8bit\n\n".to_vec();
    att.extend_from_slice(&[0xFF, 0xFE, 0x80]);
    att.extend_from_slice(b"\n--q--\n");
    c.send_bytes("a@x.y", &["b@x.y"], &att).await;
    assert_eq!(
        sink.messages()[1].parsed.as_ref().unwrap().attachments[0].bytes,
        vec![0xFF, 0xFE, 0x80]
    );
}

#[tokio::test]
async fn parts_without_headers_and_closing_delimiters_with_blanks_or_missing() {
    let sink = SmtpSink::start().await.unwrap();
    let mut c = Client::connect(&sink).await;
    // a headerless part: the first paragraph is body, not a header
    let msg = "From: a@x.y\nTo: b@x.y\nSubject: s\nContent-Type: multipart/mixed; boundary=\"q\"\n\n--q\n\nHello\n\nWorld\n--q--  \n";
    c.send("a@x.y", &["b@x.y"], msg).await;
    assert_eq!(
        observed_of(&sink)["text"],
        "Hello\n\nWorld",
        "a closing delimiter may carry trailing blanks"
    );
    // no closing delimiter at all: the open part still counts
    let open = "From: a@x.y\nTo: b@x.y\nSubject: s\nContent-Type: multipart/mixed; boundary=\"q\"\n\n--q\nContent-Type: text/plain\n\nunclosed\n";
    c.send("a@x.y", &["b@x.y"], open).await;
    assert!(
        sink.messages()[1]
            .parsed
            .as_ref()
            .unwrap()
            .text
            .starts_with("unclosed")
    );
}

#[tokio::test]
async fn file_names_in_quotes_with_semicolons_continuations_and_windows_1252() {
    let sink = SmtpSink::start().await.unwrap();
    let mut c = Client::connect(&sink).await;
    let part = |disp: &str| {
        format!(
            "From: a@x.y\nTo: b@x.y\nSubject: s\nContent-Type: multipart/mixed; boundary=\"q\"\n\n--q\nContent-Type: application/octet-stream\nContent-Disposition: {disp}\n\nx\n--q--\n"
        )
    };
    for (disp, want) in [
        ("attachment; filename=\"a;b.xlsx\"", "a;b.xlsx"),
        (
            "attachment; filename*0*=utf-8''r%C3%A9; filename*1*=sum%C3%A9.xlsx",
            "résumé.xlsx",
        ),
        (
            "attachment; filename*0=\"plain-\"; filename*1=\"parts.bin\"",
            "plain-parts.bin",
        ),
        (
            "attachment; filename*1*=sum%C3%A9.xlsx; filename*0*=utf-8''r%C3%A9",
            "résumé.xlsx",
        ),
        ("attachment; filename*=utf-8''%+1.bin", "%+1.bin"),
        (
            "attachment; filename*=windows-1252''price%80.txt",
            "price€.txt",
        ),
    ] {
        c.send("a@x.y", &["b@x.y"], &part(disp)).await;
        let got = sink
            .messages()
            .last()
            .unwrap()
            .parsed
            .clone()
            .unwrap()
            .attachments[0]
            .file_name
            .clone();
        assert_eq!(got, want, "{disp}");
    }
}

#[tokio::test]
async fn a_client_that_overruns_a_limit_is_cut_off_and_the_sink_goes_on() {
    let sink = SmtpSink::start().await.unwrap();
    let mut c = Client::connect(&sink).await;
    c.w.write_all(&vec![b'a'; 70 * 1024]).await.unwrap();
    c.w.write_all(b"\r\n").await.unwrap();
    let mut rest = String::new();
    assert_eq!(
        c.r.read_line(&mut rest).await.unwrap_or(0),
        0,
        "the connection is closed"
    );
    let mut c = Client::connect(&sink).await;
    c.send(
        "a@x.y",
        &["b@x.y"],
        "From: a@x.y\nTo: b@x.y\nSubject: ok\n\nstill works\n",
    )
    .await;
    assert_eq!(sink.messages().len(), 1);
}

#[tokio::test]
async fn what_counts_as_an_attachment_and_which_text_wins() {
    let sink = SmtpSink::start().await.unwrap();
    let mut c = Client::connect(&sink).await;
    let msg = "From: a@x.y\nTo: b@x.y\nSubject: s\nContent-Type: multipart/mixed; boundary=\"q\"\n\n\
--q\nContent-Type: text/plain\n\nfirst\n\
--q\nContent-Type: text/plain\n\nsecond\n\
--q\nContent-Type: text/plain\nContent-Disposition: attachment\n\nattached text\n\
--q\nContent-Type: image/png\n\nPNG\n--q--\n";
    c.send("a@x.y", &["b@x.y"], msg).await;
    let p = sink.messages()[0].parsed.clone().unwrap();
    assert_eq!(p.text, "first", "the first plain text is the text");
    let kinds: Vec<_> = p
        .attachments
        .iter()
        .map(|a| (a.content_type.as_str(), a.file_name.as_str()))
        .collect();
    assert_eq!(
        kinds,
        vec![("text/plain", ""), ("image/png", "")],
        "a disposition, or a non-text type, makes an attachment"
    );
}

#[tokio::test]
async fn the_first_message_is_the_one_observed_and_the_dialogue_state_is_reset() {
    let sink = SmtpSink::start().await.unwrap();
    let mut c = Client::connect(&sink).await;
    let ehlo = c.cmd("EHLO c").await;
    assert!(
        !ehlo.contains("STARTTLS") && !ehlo.contains("SIZE") && !ehlo.contains("PIPELINING"),
        "{ehlo}"
    );
    assert!(ehlo.contains("8BITMIME"));
    for n in 1..=2 {
        c.send(
            "a@x.y",
            &["b@x.y"],
            &format!("From: a@x.y\nTo: b@x.y\nSubject: mail {n}\n\nbody\n"),
        )
        .await;
    }
    assert_eq!(observed_of(&sink)["subject"], "mail 1");
    assert_eq!(
        sink.wait_for_message(Duration::from_millis(50))
            .await
            .unwrap()
            .parsed
            .unwrap()
            .subject,
        "mail 1"
    );
    // after a message the envelope is empty again; RSET and a new MAIL clear the recipients
    assert!(c.cmd("DATA").await.starts_with("503"));
    assert!(
        c.cmd("RCPT TO:<late@x.y>").await.starts_with("503"),
        "the envelope is closed after DATA"
    );
    c.cmd("MAIL FROM:<a@x.y>").await;
    c.cmd("RCPT TO:<first@x.y>").await;
    c.cmd("RSET").await;
    assert!(
        c.cmd("DATA").await.starts_with("503"),
        "RSET forgets the envelope"
    );
    c.cmd("MAIL FROM:<a@x.y>").await;
    c.cmd("RCPT TO:<first@x.y>").await;
    c.cmd("MAIL FROM:<a@x.y>").await;
    assert!(
        c.cmd("DATA").await.starts_with("503"),
        "MAIL starts a new envelope"
    );
    c.cmd("RCPT TO:<second@x.y>").await;
    assert!(c.cmd("DATA").await.starts_with("354"));
    c.w.write_all(b"From: a@x.y\r\nTo: b@x.y\r\n\r\nx\r\n.\r\n")
        .await
        .unwrap();
    c.read().await;
    assert_eq!(
        sink.messages().last().unwrap().rcpt_to,
        vec!["second@x.y".to_owned()]
    );
}

#[tokio::test]
async fn clear_forgets_the_mails_and_keeps_the_credentials_reset_forgets_both() {
    let sink = SmtpSink::start().await.unwrap();
    let mut c = Client::connect(&sink).await;
    c.cmd(&format!(
        "AUTH PLAIN {}",
        base64::engine::general_purpose::STANDARD.encode("\0u\0p")
    ))
    .await;
    c.send("a@x.y", &["b@x.y"], "From: a@x.y\nTo: b@x.y\n\nx\n")
        .await;
    sink.clear();
    assert!(sink.messages().is_empty());
    assert_eq!(sink.credentials().len(), 1);
    sink.reset();
    assert!(sink.credentials().is_empty());
}

struct Pinned {
    log: Vec<String>,
}

impl Hooks for Pinned {
    fn before<'a>(
        &'a mut self,
        step: u32,
        _l: &'a mut parity::labels::Labels,
    ) -> parity::replay::BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.log.push(format!("before {step}"));
            Ok(())
        })
    }
    fn after<'a>(
        &'a mut self,
        step: u32,
        _l: &'a mut parity::labels::Labels,
    ) -> parity::replay::BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.log.push(format!("after {step}"));
            Ok(())
        })
    }
    fn now(&self) -> i64 {
        123
    }
}

#[tokio::test]
async fn before_after_and_now_go_to_the_wrapped_hooks() {
    let mut inner = Pinned { log: vec![] };
    let mut labels =
        parity::labels::Labels::new(chrono::NaiveDate::from_ymd_opt(2026, 12, 14).unwrap(), 0);
    {
        let mut hooks = WithDoubles::new(&mut inner, None);
        hooks.before(3, &mut labels).await.unwrap();
        hooks.after(3, &mut labels).await.unwrap();
        assert_eq!(hooks.now(), 123);
        assert_eq!(
            hooks.observe(105).await,
            None,
            "no sink: left to the wrapped hooks"
        );
    }
    assert_eq!(inner.log, vec!["before 3", "after 3"]);
}

#[test]
fn a_headerless_part_with_bare_line_feeds_parses_too() {
    let raw = b"From: a@x.y\nTo: b@x.y\nContent-Type: multipart/mixed; boundary=\"q\"\n\n--q\n\nHello\n\nWorld\n--q--\n";
    let p = parity::doubles::smtp::parse_message(raw).unwrap();
    assert_eq!(p.text.trim(), "Hello\n\nWorld");
}

#[test]
fn quoted_printable_edge_cases_and_the_end_of_a_part() {
    let qp = |body: &str| {
        let raw = format!(
            "From: a@x.y\nTo: b@x.y\nContent-Type: text/plain; charset=utf-8\nContent-Transfer-Encoding: quoted-printable\n\n{body}"
        );
        parity::doubles::smtp::parse_message(raw.as_bytes())
            .unwrap()
            .text
    };
    assert_eq!(qp("a=\nb"), "ab", "a soft break with a bare line feed");
    assert_eq!(qp("a=\r\nb"), "ab", "and with CRLF");
    assert_eq!(qp("x=ZZy"), "x=ZZy", "an `=` that is not an escape stays");
    assert_eq!(qp("caf=c3=a9"), "café", "lower-case hex digits");
    // the line break before a boundary is the boundary's, CRLF included
    let raw = "From: a@x.y\r\nTo: b@x.y\r\nContent-Type: multipart/mixed; boundary=\"q\"\r\n\r\n--q\r\nContent-Type: text/plain\r\n\r\nexact\r\n--q--\r\n";
    assert_eq!(
        parity::doubles::smtp::parse_message(raw.as_bytes())
            .unwrap()
            .text,
        "exact"
    );
}

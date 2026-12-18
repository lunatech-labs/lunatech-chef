//! U-00b2: the doubles inside the replay loop, on the real golden: the workbook steps judged from
//! the stored legacy bytes, and step 105 (the monthly mail) through the SMTP sink.

#![allow(clippy::unwrap_used, clippy::expect_used)] // test binary: panics are the failure signal

use std::io::Write;
use std::time::Duration;

use base64::Engine;
use parity::client::ClientConfig;
use parity::doubles::clock::SharedClock;
use parity::doubles::hooks::WithDoubles;
use parity::doubles::keycloak::FakeKeycloak;
use parity::doubles::smtp::SmtpSink;
use parity::manifest::Manifest;
use parity::outcome::Outcome;
use parity::replay::{BoxFuture, Hooks, NoHooks, NoTokens, Replay, Selection};
use parity::scenario::Scenario;
use parity::{golden_dir, manifest_path};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

fn world() -> (Scenario, Manifest) {
    (
        Scenario::load(&golden_dir()).unwrap(),
        Manifest::load(&manifest_path()).unwrap(),
    )
}

/// Answers every request with `body` as a spreadsheet (the legacy's base64 text).
async fn report_server(body: Vec<u8>) -> String {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = listener.accept().await else {
                return;
            };
            let body = body.clone();
            tokio::spawn(async move {
                let mut got = Vec::new();
                let mut buf = [0u8; 2048];
                while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                    match s.read(&mut buf).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => got.extend_from_slice(&buf[..n]),
                    }
                }
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/vnd.openxmlformats-officedocument.spreadsheetml.sheet\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(head.as_bytes()).await;
                let _ = s.write_all(&body).await;
            });
        }
    });
    addr
}

fn real_body(step: u32) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/fixtures/workbooks/{step:03}.b64",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

#[tokio::test]
async fn the_real_report_steps_match_through_the_loop_with_the_fake_keycloak_and_the_dump() {
    let (sc, m) = world();
    let keycloak = FakeKeycloak::start(SharedClock::new(1_797_249_600))
        .await
        .unwrap();
    // step 79's body was captured a day later than its golden: see `tests/workbook.rs`
    for step in [80, 81, 118, 121] {
        let addr = report_server(real_body(step)).await;
        let mut inner = NoHooks;
        let mut hooks = WithDoubles::new(&mut inner, None);
        let r = Replay::new(&sc, &m, addr, ClientConfig::default(), ["U-06", "U-00a"])
            .run(&Selection::Steps(vec![step]), &keycloak, &mut hooks)
            .await
            .unwrap();
        assert_eq!(
            r.steps[0].1,
            Outcome::Matched,
            "step {step}: {}",
            r.summary()
        );
    }
}

/// An xlsx with one sheet per golden `{"sheet", "cells"}`, cells as inline strings.
fn xlsx_of(workbook: &Value) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default();
    let mut put = |name: &str, body: &str| {
        z.start_file(name, opts).unwrap();
        z.write_all(body.as_bytes()).unwrap();
    };
    let main = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let rel = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    let sheets = workbook.as_array().unwrap();
    let mut wb = String::new();
    let mut rels = String::new();
    for (i, s) in sheets.iter().enumerate() {
        wb.push_str(&format!(
            r#"<sheet name="{}" sheetId="{}" r:id="rId{}"/>"#,
            s["sheet"].as_str().unwrap(),
            i + 1,
            i + 1
        ));
        rels.push_str(&format!(
            r#"<Relationship Id="rId{}" Target="worksheets/sheet{}.xml"/>"#,
            i + 1,
            i + 1
        ));
        let cells: String = s["cells"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(r, v)| {
                format!(
                    r#"<c r="{r}" t="inlineStr"><is><t>{}</t></is></c>"#,
                    v.as_str().unwrap()
                )
            })
            .collect();
        put(
            &format!("xl/worksheets/sheet{}.xml", i + 1),
            &format!(
                r#"<worksheet xmlns="{main}"><sheetData><row>{cells}</row></sheetData></worksheet>"#
            ),
        );
    }
    put(
        "xl/workbook.xml",
        &format!(r#"<workbook xmlns="{main}" xmlns:r="{rel}"><sheets>{wb}</sheets></workbook>"#),
    );
    put(
        "xl/_rels/workbook.xml.rels",
        &format!(
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#
        ),
    );
    z.finish().unwrap().into_inner()
}

/// The monthly job, played by the test: sends the mail the golden E-01 records, through SMTP.
struct SendsTheMail {
    addr: String,
    mail: String,
}

impl Hooks for SendsTheMail {
    fn trigger<'a>(&'a mut self, name: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            if name != "monthly-report" || self.mail.is_empty() {
                return Ok(()); // the job sends nothing
            }
            let (r, mut w) = TcpStream::connect(&self.addr)
                .await
                .map_err(|e| e.to_string())?
                .into_split();
            let mut r = BufReader::new(r);
            let mut line = String::new();
            r.read_line(&mut line).await.map_err(|e| e.to_string())?;
            let script = format!(
                "EHLO c\r\nMAIL FROM:<chef@lunatech.nl>\r\nRCPT TO:<golden-capture@example.invalid>\r\nDATA\r\n{}\r\n.\r\nQUIT\r\n",
                self.mail.replace('\n', "\r\n")
            );
            w.write_all(script.as_bytes())
                .await
                .map_err(|e| e.to_string())?;
            let mut all = String::new();
            let _ = tokio::time::timeout(Duration::from_secs(5), r.read_to_string(&mut all)).await;
            Ok(())
        })
    }
}

fn mail_from_golden(expected: &Value, subject: &str) -> String {
    let att = &expected["attachments"][0];
    let b64 = base64::engine::general_purpose::STANDARD.encode(xlsx_of(&att["workbook"]));
    let wrapped: Vec<&str> = b64
        .as_bytes()
        .chunks(76)
        .map(|c| std::str::from_utf8(c).unwrap())
        .collect();
    format!(
        "From: {}\nTo: {}\nSubject: {subject}\nMIME-Version: 1.0\nContent-Type: multipart/mixed; boundary=\"gb\"\n\n--gb\nContent-Type: text/plain; charset=utf-8\n\n{}\n--gb\nContent-Type: {}\nContent-Disposition: attachment; filename=\"{}\"\nContent-Transfer-Encoding: base64\n\n{}\n--gb--",
        expected["from"].as_str().unwrap(),
        expected["to"][0].as_str().unwrap(),
        expected["text"].as_str().unwrap(),
        att["contentType"].as_str().unwrap(),
        att["fileName"].as_str().unwrap(),
        wrapped.join("\n"),
    )
}

async fn run_105(subject_override: Option<&str>, send: bool) -> Outcome {
    let (sc, m) = world();
    let step = sc.step(105).unwrap();
    let sink = SmtpSink::start().await.unwrap();
    let subject = subject_override.unwrap_or(step.expected_raw["subject"].as_str().unwrap());
    let mut job = SendsTheMail {
        addr: sink.addr.clone(),
        mail: if send {
            mail_from_golden(&step.expected_raw, subject)
        } else {
            String::new()
        },
    };
    let mut hooks = WithDoubles::new(&mut job, Some(&sink));
    hooks.mail_deadline = Duration::from_millis(300);
    let r = Replay::new(&sc, &m, "127.0.0.1:1", ClientConfig::default(), ["U-08"])
        .run(&Selection::Steps(vec![105]), &NoTokens, &mut hooks)
        .await
        .unwrap();
    r.steps[0].1.clone()
}

#[tokio::test]
async fn step_105_is_matched_from_a_mail_built_from_the_golden_and_sent_by_smtp() {
    assert_eq!(run_105(None, true).await, Outcome::Matched);
}

#[tokio::test]
async fn step_105_differs_for_another_subject_and_for_no_mail_never_deferred() {
    assert!(matches!(
        run_105(Some("Another subject"), true).await,
        Outcome::Differs(_)
    ));
    let none = run_105(None, false).await;
    let Outcome::Differs(d) = none else {
        panic!("a missing mail must differ, got {none:?}")
    };
    assert!(
        d[0].actual
            .to_string()
            .contains("no email reached the SMTP sink")
    );
}

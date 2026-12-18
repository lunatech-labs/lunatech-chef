//! A fake Slack: the three methods of `SlackApiClient.kt` (`users.list`, `conversations.open`,
//! `chat.postMessage`) on port 0, behind the service's configurable base URL (IMP-1-11). Each
//! method answers the next scripted body (the last one repeats); every request is recorded: the
//! method, the `Authorization` header and the form fields, decoded. Raw tokio like the other
//! doubles, `Connection: close`. Dev-only; nothing here is service code.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

/// One request as the fake saw it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    /// `users.list`, `conversations.open`, `chat.postMessage` (the path after the base).
    pub method: String,
    pub authorization: Option<String>,
    pub content_type: Option<String>,
    /// The body as it came on the wire.
    pub body: String,
    /// The form fields in order, percent-decoded (`+` is a space).
    pub fields: Vec<(String, String)>,
}

impl Call {
    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Default)]
struct State {
    calls: Vec<Call>,
    /// per method: the scripted answers, the last one kept for ever
    scripts: Vec<(String, VecDeque<Answer>)>,
}

/// What a method answers: a status and a body (a raw text, so that a body that is not JSON can
/// be scripted), or the connection dropped without an answer.
#[derive(Debug, Clone)]
pub enum Answer {
    Body(u16, String),
    Drop,
}

pub struct FakeSlack {
    /// The base URL to give the service: `http://127.0.0.1:port` (no trailing slash).
    pub base_url: String,
    state: Arc<Mutex<State>>,
    server: JoinHandle<()>,
}

impl Drop for FakeSlack {
    fn drop(&mut self) {
        self.server.abort();
    }
}

fn lock(s: &Mutex<State>) -> std::sync::MutexGuard<'_, State> {
    s.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(b) => {
                        out.push(b);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl FakeSlack {
    pub async fn start() -> Result<FakeSlack, String> {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|e| e.to_string())?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        let server = tokio::spawn(async move {
            while let Ok((mut sock, _)) = listener.accept().await {
                let state = shared.clone();
                tokio::spawn(async move {
                    let mut raw = Vec::new();
                    let mut buf = [0u8; 4096];
                    let (head_end, length) = loop {
                        let Ok(n) = sock.read(&mut buf).await else {
                            return;
                        };
                        if n == 0 {
                            return;
                        }
                        raw.extend_from_slice(&buf[..n]);
                        if let Some(at) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                            let head = String::from_utf8_lossy(&raw[..at]).to_lowercase();
                            let length = head
                                .lines()
                                .find_map(|l| l.strip_prefix("content-length:"))
                                .and_then(|v| v.trim().parse::<usize>().ok())
                                .unwrap_or(0);
                            break (at + 4, length);
                        }
                    };
                    while raw.len() < head_end + length {
                        let Ok(n) = sock.read(&mut buf).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        raw.extend_from_slice(&buf[..n]);
                    }
                    let head = String::from_utf8_lossy(&raw[..head_end]).into_owned();
                    let body = String::from_utf8_lossy(&raw[head_end..]).into_owned();
                    let mut lines = head.lines();
                    let target = lines
                        .next()
                        .and_then(|l| l.split(' ').nth(1))
                        .unwrap_or("/")
                        .to_owned();
                    let header = |name: &str| {
                        head.lines().skip(1).find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            k.eq_ignore_ascii_case(name).then(|| v.trim().to_owned())
                        })
                    };
                    let method = target.trim_start_matches('/').to_owned();
                    let fields = body
                        .split('&')
                        .filter(|p| !p.is_empty())
                        .map(|p| {
                            let (k, v) = p.split_once('=').unwrap_or((p, ""));
                            (percent_decode(k), percent_decode(v))
                        })
                        .collect();
                    let answer = {
                        let mut st = lock(&state);
                        st.calls.push(Call {
                            method: method.clone(),
                            authorization: header("authorization"),
                            content_type: header("content-type"),
                            body: body.clone(),
                            fields,
                        });
                        match st.scripts.iter_mut().find(|(m, _)| *m == method) {
                            Some((_, q)) if q.len() > 1 => q.pop_front(),
                            Some((_, q)) => q.front().cloned(),
                            None => None,
                        }
                    };
                    match answer {
                        Some(Answer::Body(status, text)) => {
                            let reply = format!(
                                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{text}",
                                text.len()
                            );
                            let _ = sock.write_all(reply.as_bytes()).await;
                        }
                        Some(Answer::Drop) => {}
                        None => {
                            let _ = sock
                                .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                                .await;
                        }
                    }
                });
            }
        });
        Ok(FakeSlack {
            base_url: format!("http://{addr}"),
            state,
            server,
        })
    }

    /// Scripts `method`: each call takes the next answer; the last stays.
    pub fn script(&self, method: &str, answers: Vec<Answer>) {
        let mut st = lock(&self.state);
        st.scripts.retain(|(m, _)| m != method);
        st.scripts.push((method.to_owned(), answers.into()));
    }

    /// Shorthand: `method` always answers `body` with a 200.
    pub fn answer(&self, method: &str, body: &str) {
        self.script(method, vec![Answer::Body(200, body.to_owned())]);
    }

    pub fn calls(&self) -> Vec<Call> {
        lock(&self.state).calls.clone()
    }

    pub fn calls_to(&self, method: &str) -> Vec<Call> {
        self.calls()
            .into_iter()
            .filter(|c| c.method == method)
            .collect()
    }
}

//! A local SMTP sink on port 0 for the monthly mail (E-01): it speaks enough SMTP for the
//! service's mailer (`EHLO` advertising `AUTH PLAIN LOGIN` and `8BITMIME`, no `STARTTLS`; the TLS
//! path is not covered), records the credentials it was given, and parses every message into the
//! fields `golden/E-01` compares. Message-ID, Date, MIME boundaries and transfer encodings are
//! not compared (`parity.md`, Emails).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

use super::workbook::{b64decode, dump_xlsx};

/// One attachment of a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attachment {
    pub file_name: String,
    /// Lower case, parameters stripped (`application/vnd.ms-excel`).
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// The fields of a message the comparison reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    /// The bare address of the `From` header.
    pub from: String,
    /// The bare addresses of the `To` header (display names dropped).
    pub to: Vec<String>,
    pub subject: String,
    pub text: String,
    pub attachments: Vec<Attachment>,
}

/// A message as received: the envelope, the bytes, and what could be read from them.
#[derive(Debug, Clone)]
pub struct Mail {
    pub mail_from: String,
    pub rcpt_to: Vec<String>,
    pub raw: Vec<u8>,
    pub parsed: Result<Parsed, String>,
}

#[derive(Default)]
struct State {
    mails: Vec<Mail>,
    credentials: Vec<(String, String)>,
}

pub struct SmtpSink {
    /// `127.0.0.1:port`
    pub addr: String,
    state: Arc<Mutex<State>>,
    server: JoinHandle<()>,
}

impl Drop for SmtpSink {
    fn drop(&mut self) {
        self.server.abort();
    }
}

fn lock(s: &Mutex<State>) -> std::sync::MutexGuard<'_, State> {
    s.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl SmtpSink {
    pub async fn start() -> Result<SmtpSink, String> {
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|e| e.to_string())?;
        let addr = listener
            .local_addr()
            .map_err(|e| e.to_string())?
            .to_string();
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        let server = tokio::spawn(async move {
            loop {
                let Ok((socket, _)) = listener.accept().await else {
                    return;
                };
                let shared = shared.clone();
                tokio::spawn(async move {
                    // a client that aborts is not an error of the sink
                    let _ = converse(socket, shared).await;
                });
            }
        });
        Ok(SmtpSink {
            addr,
            state,
            server,
        })
    }

    pub fn messages(&self) -> Vec<Mail> {
        lock(&self.state).mails.clone()
    }

    /// The `(user, password)` of every `AUTH` that succeeded, in order.
    pub fn credentials(&self) -> Vec<(String, String)> {
        lock(&self.state).credentials.clone()
    }

    pub fn clear(&self) {
        let mut s = lock(&self.state);
        s.mails.clear();
        s.credentials.clear();
    }

    /// Waits until a message has arrived, up to `deadline`.
    pub async fn wait_for_message(&self, deadline: Duration) -> Option<Mail> {
        let start = tokio::time::Instant::now();
        loop {
            if let Some(m) = self.messages().into_iter().next() {
                return Some(m);
            }
            if start.elapsed() >= deadline {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// The first message in the shape of `golden/E-01` (`capture.py:520-529`): `from`, `to`,
    /// `subject`, `text` (trimmed, line ends as LF) and the attachments with the dump of their workbook.
    pub fn observed(&self) -> Option<Value> {
        self.messages().first().map(observe)
    }
}

/// A message in the shape of `golden/E-01`.
pub fn observe(mail: &Mail) -> Value {
    match &mail.parsed {
        Err(e) => json!({"error": format!("the message could not be read: {e}")}),
        Ok(p) => json!({
            "from": p.from,
            "to": p.to,
            "subject": p.subject,
            "text": p.text.replace("\r\n", "\n").trim(),
            "attachments": p.attachments.iter().map(|a| json!({
                "fileName": a.file_name,
                "contentType": a.content_type,
                "workbook": dump_xlsx(&a.bytes).unwrap_or_else(|e| json!({"error": e})),
            })).collect::<Vec<_>>(),
        }),
    }
}

async fn reply(w: &mut (impl AsyncWriteExt + Unpin), text: &str) -> std::io::Result<()> {
    w.write_all(text.as_bytes()).await?;
    w.write_all(b"\r\n").await
}

/// The text between `<` and `>` of `MAIL FROM:<a@b> SIZE=1`, else the first word.
fn envelope_address(arg: &str) -> String {
    let rest = arg.split_once(':').map_or("", |(_, r)| r).trim();
    match (rest.find('<'), rest.find('>')) {
        (Some(a), Some(b)) if a < b => rest[a + 1..b].trim().to_owned(),
        _ => rest.split_whitespace().next().unwrap_or("").to_owned(),
    }
}

async fn read_line(
    r: &mut BufReader<tokio::net::tcp::OwnedReadHalf>,
) -> std::io::Result<Option<String>> {
    let mut buf = Vec::new();
    if r.read_until(b'\n', &mut buf).await? == 0 {
        return Ok(None);
    }
    while matches!(buf.last(), Some(b'\n' | b'\r')) {
        buf.pop();
    }
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

fn plain_credentials(b64: &str) -> Option<(String, String)> {
    let raw = b64decode(b64.as_bytes()).ok()?;
    let mut parts = raw.split(|b| *b == 0);
    let _authzid = parts.next()?;
    let user = parts.next()?;
    let pass = parts.next()?;
    Some((
        String::from_utf8_lossy(user).into_owned(),
        String::from_utf8_lossy(pass).into_owned(),
    ))
}

fn text_of(b64: &str) -> String {
    b64decode(b64.as_bytes())
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
}

async fn converse(socket: TcpStream, state: Arc<Mutex<State>>) -> std::io::Result<()> {
    let (read, mut w) = socket.into_split();
    let mut r = BufReader::new(read);
    reply(&mut w, "220 parity-sink ESMTP ready").await?;
    let mut mail_from: Option<String> = None;
    let mut rcpt: Vec<String> = Vec::new();
    while let Some(line) = read_line(&mut r).await? {
        let (verb, arg) = line.split_once(' ').unwrap_or((&line, ""));
        match verb.to_ascii_uppercase().as_str() {
            "EHLO" => {
                reply(
                    &mut w,
                    "250-parity-sink\r\n250-AUTH PLAIN LOGIN\r\n250 8BITMIME",
                )
                .await?;
            }
            "HELO" => reply(&mut w, "250 parity-sink").await?,
            "AUTH" => {
                let mut words = arg.split_whitespace();
                let creds = match words.next().map(str::to_ascii_uppercase).as_deref() {
                    Some("PLAIN") => {
                        let initial = match words.next() {
                            Some(i) => i.to_owned(),
                            None => {
                                reply(&mut w, "334 ").await?;
                                read_line(&mut r).await?.unwrap_or_default()
                            }
                        };
                        plain_credentials(&initial)
                    }
                    Some("LOGIN") => {
                        let user = match words.next() {
                            Some(u) => u.to_owned(),
                            None => {
                                reply(&mut w, "334 VXNlcm5hbWU6").await?;
                                read_line(&mut r).await?.unwrap_or_default()
                            }
                        };
                        reply(&mut w, "334 UGFzc3dvcmQ6").await?;
                        let pass = read_line(&mut r).await?.unwrap_or_default();
                        Some((text_of(&user), text_of(&pass)))
                    }
                    _ => None,
                };
                match creds {
                    Some(c) => {
                        lock(&state).credentials.push(c);
                        reply(&mut w, "235 2.7.0 Authentication successful").await?;
                    }
                    None => reply(&mut w, "504 5.5.4 Unrecognized authentication type").await?,
                }
            }
            "MAIL" => {
                mail_from = Some(envelope_address(arg));
                rcpt.clear();
                reply(&mut w, "250 2.1.0 OK").await?;
            }
            "RCPT" => {
                if mail_from.is_none() {
                    reply(&mut w, "503 5.5.1 MAIL first").await?;
                } else {
                    rcpt.push(envelope_address(arg));
                    reply(&mut w, "250 2.1.5 OK").await?;
                }
            }
            "DATA" => {
                let Some(from) = mail_from.clone().filter(|_| !rcpt.is_empty()) else {
                    reply(&mut w, "503 5.5.1 MAIL and RCPT first").await?;
                    continue;
                };
                reply(&mut w, "354 End data with <CR><LF>.<CR><LF>").await?;
                let mut raw: Vec<u8> = Vec::new();
                loop {
                    let Some(l) = read_line(&mut r).await? else {
                        return Ok(()); // the client went away in the middle of a message
                    };
                    if l == "." {
                        break;
                    }
                    let l = l
                        .strip_prefix('.')
                        .filter(|_| l.starts_with(".."))
                        .unwrap_or(&l);
                    raw.extend_from_slice(l.as_bytes());
                    raw.extend_from_slice(b"\r\n");
                }
                let parsed = parse_message(&raw);
                lock(&state).mails.push(Mail {
                    mail_from: from,
                    rcpt_to: std::mem::take(&mut rcpt),
                    raw,
                    parsed,
                });
                mail_from = None;
                reply(&mut w, "250 2.0.0 OK queued").await?;
            }
            "RSET" => {
                mail_from = None;
                rcpt.clear();
                reply(&mut w, "250 2.0.0 OK").await?;
            }
            "NOOP" => reply(&mut w, "250 2.0.0 OK").await?,
            "QUIT" => {
                reply(&mut w, "221 2.0.0 Bye").await?;
                return Ok(());
            }
            _ => reply(&mut w, "502 5.5.2 Command not recognized").await?,
        }
    }
    Ok(())
}

// ---- MIME ----

#[derive(Debug, Default)]
struct Headers(Vec<(String, String)>);

impl Headers {
    fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Splits a message or part into headers (unfolded, names lower-cased) and body, at the first
/// blank line (CRLF or LF).
fn split_part(raw: &[u8]) -> (Headers, &[u8]) {
    let text_end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| (i, i + 4));
    let lf_end = raw
        .windows(2)
        .position(|w| w == b"\n\n")
        .map(|i| (i, i + 2));
    let (head_end, body_start) = match (text_end, lf_end) {
        (Some(a), Some(b)) => {
            if a.0 <= b.0 {
                a
            } else {
                b
            }
        }
        (Some(a), None) => a,
        (None, Some(b)) => b,
        (None, None) => (raw.len(), raw.len()),
    };
    let head = String::from_utf8_lossy(&raw[..head_end]).into_owned();
    let mut headers: Vec<(String, String)> = Vec::new();
    for line in head.lines() {
        if line.starts_with([' ', '\t']) {
            if let Some((_, v)) = headers.last_mut() {
                v.push(' ');
                v.push_str(line.trim());
            }
        } else if let Some((n, v)) = line.split_once(':') {
            headers.push((n.trim().to_ascii_lowercase(), v.trim().to_owned()));
        }
    }
    (Headers(headers), &raw[body_start..])
}

fn charset_decode(bytes: &[u8], charset: &str) -> String {
    match charset.to_ascii_lowercase().as_str() {
        "iso-8859-1" | "latin1" | "windows-1252" => bytes.iter().map(|b| char::from(*b)).collect(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn quoted_printable(body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(body.len());
    let mut i = 0;
    let hex = |b: u8| {
        char::from(b)
            .to_digit(16)
            .and_then(|d| u8::try_from(d).ok())
    };
    while i < body.len() {
        match body[i] {
            b'=' => {
                if body.get(i + 1) == Some(&b'\r') && body.get(i + 2) == Some(&b'\n') {
                    i += 3; // soft line break
                } else if body.get(i + 1) == Some(&b'\n') {
                    i += 2;
                } else if let (Some(h), Some(l)) = (
                    body.get(i + 1).copied().and_then(hex),
                    body.get(i + 2).copied().and_then(hex),
                ) {
                    out.push(h * 16 + l);
                    i += 3;
                } else {
                    out.push(b'=');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    out
}

/// RFC 2047 encoded words (`=?charset?B|Q?text?=`); words separated only by whitespace join.
fn decode_words(value: &str) -> String {
    let mut out = String::new();
    let mut rest = value;
    let mut last_was_word = false;
    while let Some(start) = rest.find("=?") {
        let (before, tail) = rest.split_at(start);
        let parsed = tail[2..].splitn(4, '?').collect::<Vec<_>>();
        let word = match parsed.as_slice() {
            [charset, enc, text, after] if after.starts_with('=') && !text.contains(' ') => {
                let bytes = match enc.to_ascii_uppercase().as_str() {
                    "B" => b64decode(text.as_bytes()).ok(),
                    "Q" => Some(quoted_printable(text.replace('_', " ").as_bytes())),
                    _ => None,
                };
                bytes.map(|b| {
                    (
                        charset_decode(&b, charset),
                        2 + charset.len() + 1 + enc.len() + 1 + text.len() + 2,
                    )
                })
            }
            _ => None,
        };
        match word {
            Some((decoded, len)) => {
                if !(last_was_word && before.trim().is_empty()) {
                    out.push_str(before);
                }
                out.push_str(&decoded);
                rest = &tail[len..];
                last_was_word = true;
            }
            None => {
                out.push_str(before);
                out.push_str("=?");
                rest = &tail[2..];
                last_was_word = false;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The bare addresses of an address list (`Name <a@b>, c@d`).
fn addresses(value: &str) -> Vec<String> {
    let mut items: Vec<String> = Vec::new();
    let (mut cur, mut quoted, mut angle) = (String::new(), false, false);
    for c in value.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                cur.push(c);
            }
            '<' if !quoted => {
                angle = true;
                cur.push(c);
            }
            '>' if !quoted => {
                angle = false;
                cur.push(c);
            }
            ',' if !quoted && !angle => items.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    items.push(cur);
    items
        .iter()
        .filter_map(|i| {
            let i = i.trim();
            match (i.rfind('<'), i.rfind('>')) {
                (Some(a), Some(b)) if a < b => Some(i[a + 1..b].trim().to_owned()),
                _ if i.is_empty() => None,
                _ => Some(i.to_owned()),
            }
        })
        .collect()
}

/// `type/subtype; k=v; k="v"` into the lower-cased type and its parameters.
fn media_type(value: &str) -> (String, Vec<(String, String)>) {
    let mut parts = value.split(';');
    let kind = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    let params = parts
        .filter_map(|p| {
            let (k, v) = p.split_once('=')?;
            Some((
                k.trim().to_ascii_lowercase(),
                v.trim().trim_matches('"').to_owned(),
            ))
        })
        .collect();
    (kind, params)
}

fn param<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

fn percent_decode(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && let Some(h) = s
                .get(i + 1..i + 3)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(h);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

/// The file name of a part: `filename*=` (RFC 2231), `filename=` of the disposition, else the
/// `name=` of the content type.
fn file_name(
    disposition: &[(String, String)],
    content_type: &[(String, String)],
) -> Option<String> {
    if let Some(ext) = param(disposition, "filename*") {
        let mut it = ext.splitn(3, '\'');
        if let (Some(charset), Some(_lang), Some(text)) = (it.next(), it.next(), it.next()) {
            return Some(charset_decode(&percent_decode(text), charset));
        }
    }
    param(disposition, "filename")
        .or_else(|| param(content_type, "name"))
        .map(decode_words)
}

fn body_bytes(headers: &Headers, body: &[u8]) -> Vec<u8> {
    match headers
        .get("content-transfer-encoding")
        .map(|v| v.trim().to_ascii_lowercase())
        .as_deref()
    {
        Some("base64") => b64decode(body).unwrap_or_default(),
        Some("quoted-printable") => quoted_printable(body),
        _ => body.to_vec(),
    }
}

#[derive(Default)]
struct Collected {
    text: Option<String>,
    attachments: Vec<Attachment>,
}

fn walk(raw: &[u8], out: &mut Collected, depth: usize) -> Result<(), String> {
    if depth > 16 {
        return Err("MIME nested too deeply".into());
    }
    let (headers, body) = split_part(raw);
    let (kind, params) = media_type(headers.get("content-type").unwrap_or("text/plain"));
    if kind.starts_with("multipart/") {
        let boundary = param(&params, "boundary").ok_or("multipart without a boundary")?;
        let delim = format!("--{boundary}");
        let text = body;
        let mut parts: Vec<&[u8]> = Vec::new();
        let mut start: Option<usize> = None;
        let mut pos = 0;
        while pos < text.len() {
            let end = text[pos..]
                .iter()
                .position(|b| *b == b'\n')
                .map_or(text.len(), |i| pos + i + 1);
            let line = String::from_utf8_lossy(&text[pos..end]);
            let line = line.trim_end_matches(['\r', '\n']);
            if line == delim || line == format!("{delim}--") {
                if let Some(s) = start {
                    // the line break before the delimiter belongs to the delimiter
                    let mut e = pos;
                    if e > s && text[e - 1] == b'\n' {
                        e -= 1;
                    }
                    if e > s && text[e - 1] == b'\r' {
                        e -= 1;
                    }
                    parts.push(&text[s..e]);
                }
                start = if line == delim { Some(end) } else { None };
            }
            pos = end;
        }
        for p in parts {
            walk(p, out, depth + 1)?;
        }
        return Ok(());
    }
    let (disposition_kind, disposition) =
        media_type(headers.get("content-disposition").unwrap_or(""));
    let name = file_name(&disposition, &params);
    let bytes = body_bytes(&headers, body);
    let is_attachment =
        disposition_kind == "attachment" || name.is_some() || !kind.starts_with("text/");
    if is_attachment {
        out.attachments.push(Attachment {
            file_name: name.unwrap_or_default(),
            content_type: kind,
            bytes,
        });
    } else if kind == "text/plain" && out.text.is_none() {
        out.text = Some(charset_decode(
            &bytes,
            param(&params, "charset").unwrap_or("utf-8"),
        ));
    }
    Ok(())
}

/// Reads the fields the comparison needs from the bytes of a message.
pub fn parse_message(raw: &[u8]) -> Result<Parsed, String> {
    let (headers, _) = split_part(raw);
    let from = addresses(headers.get("from").ok_or("no From header")?)
        .into_iter()
        .next()
        .ok_or("empty From header")?;
    let mut out = Collected::default();
    walk(raw, &mut out, 0)?;
    Ok(Parsed {
        from,
        to: addresses(headers.get("to").unwrap_or("")),
        subject: decode_words(headers.get("subject").unwrap_or("")),
        text: out.text.unwrap_or_default(),
        attachments: out.attachments,
    })
}

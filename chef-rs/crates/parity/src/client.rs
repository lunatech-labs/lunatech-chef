//! A raw HTTP/1.1 client: the exact request target, headers and body bytes, because a URL
//! library would normalise `%zz`, `//offices` and a trailing slash, and several golden steps
//! depend on them. Every failure is a value ([`ClientError`]), never a panic.

use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

#[derive(Debug, Clone)]
pub struct ClientConfig {
    /// The whole exchange: connect, write, read.
    pub timeout: Duration,
    /// The size of one status or header block.
    pub max_head: usize,
    pub max_headers: usize,
    pub max_body: usize,
}

impl Default for ClientConfig {
    fn default() -> Self {
        ClientConfig {
            timeout: Duration::from_secs(10),
            max_head: 64 * 1024,
            max_headers: 100,
            max_body: 16 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    pub method: String,
    /// Sent exactly as it is.
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    /// Lower-case names, every header as its own entry, in the order received.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    /// The first value of a header (`headers.get`).
    pub fn first(&self, name: &str) -> Option<&str> {
        let name = name.to_ascii_lowercase();
        self.headers
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.as_str())
    }

    /// Every value joined by `, ` (`getheader`); `None` when the header is absent. An empty value
    /// is `Some("")`, not absent.
    pub fn joined(&self, name: &str) -> Option<String> {
        let name = name.to_ascii_lowercase();
        let values: Vec<&str> = self
            .headers
            .iter()
            .filter(|(n, _)| *n == name)
            .map(|(_, v)| v.as_str())
            .collect();
        (!values.is_empty()).then(|| values.join(", "))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientError {
    /// The request itself is not sendable (a space or a line break in the target, a bad header).
    BadRequest(String),
    Refused(String),
    Timeout,
    /// The connection ended or broke before a whole response.
    Reset(String),
    /// What came back is not an HTTP/1.1 response, or breaks a limit.
    Malformed(String),
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClientError::BadRequest(s) => write!(f, "bad request: {s}"),
            ClientError::Refused(s) => write!(f, "connection refused: {s}"),
            ClientError::Timeout => f.write_str("timeout"),
            ClientError::Reset(s) => write!(f, "connection lost: {s}"),
            ClientError::Malformed(s) => write!(f, "malformed response: {s}"),
        }
    }
}

fn is_token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b))
}

/// The bytes of a request. Refuses what could split it: a space or a control character in the
/// target, a line break in a header.
pub fn encode(req: &HttpRequest) -> Result<Vec<u8>, ClientError> {
    let bad = |what: &str| Err(ClientError::BadRequest(what.to_owned()));
    if !is_token(&req.method) {
        return bad("the method is not a token");
    }
    if req.target.is_empty() || req.target.bytes().any(|b| b <= b' ' || b == 0x7f) {
        return bad("the target holds a space or a control character");
    }
    let mut out = format!("{} {} HTTP/1.1\r\n", req.method, req.target).into_bytes();
    for (name, value) in &req.headers {
        if !is_token(name) {
            return bad("a header name is not a token");
        }
        if value.bytes().any(|b| b == b'\r' || b == b'\n' || b == 0) {
            return bad("a header value holds a line break");
        }
        out.extend_from_slice(format!("{name}: {value}\r\n").as_bytes());
    }
    out.extend_from_slice(b"\r\n");
    if let Some(body) = &req.body {
        out.extend_from_slice(body);
    }
    Ok(out)
}

/// One line without its line end, at most `limit` bytes; `None` at the end of the stream.
async fn read_line<R: AsyncBufReadExt + Unpin>(
    rd: &mut R,
    limit: usize,
) -> Result<Option<Vec<u8>>, ClientError> {
    let mut buf = Vec::new();
    let n = (&mut *rd)
        .take(limit as u64 + 1)
        .read_until(b'\n', &mut buf)
        .await
        .map_err(|e| ClientError::Reset(e.to_string()))?;
    if n == 0 {
        return Ok(None);
    }
    if buf.len() > limit {
        return Err(ClientError::Malformed(
            "a line is longer than the limit".into(),
        ));
    }
    if buf.last() != Some(&b'\n') {
        return Err(ClientError::Reset("the stream ended inside a line".into()));
    }
    buf.pop();
    if buf.last() == Some(&b'\r') {
        buf.pop();
    }
    Ok(Some(buf))
}

type Head = (u16, Vec<(String, String)>);

async fn read_head<R: AsyncBufReadExt + Unpin>(
    rd: &mut R,
    cfg: &ClientConfig,
) -> Result<Head, ClientError> {
    let malformed = |s: &str| ClientError::Malformed(s.to_owned());
    let Some(line) = read_line(rd, cfg.max_head).await? else {
        return Err(ClientError::Reset("closed before a response".into()));
    };
    let line = String::from_utf8_lossy(&line).into_owned();
    let mut parts = line.split([' ', '\t']).filter(|p| !p.is_empty());
    let (Some(version), Some(code)) = (parts.next(), parts.next()) else {
        return Err(malformed("no status line"));
    };
    if !version.starts_with("HTTP/1.") {
        return Err(malformed("not HTTP/1.x"));
    }
    let status: u16 = code
        .parse()
        .ok()
        .filter(|s| (100..=999).contains(s))
        .ok_or_else(|| malformed("the status is not a three-digit number"))?;
    let mut headers = Vec::new();
    let mut used = line.len();
    loop {
        let Some(line) = read_line(rd, cfg.max_head).await? else {
            return Err(ClientError::Reset("closed inside the headers".into()));
        };
        if line.is_empty() {
            return Ok((status, headers));
        }
        used += line.len() + 2;
        if used > cfg.max_head || headers.len() >= cfg.max_headers {
            return Err(malformed("the header block is over the limit"));
        }
        if line[0] == b' ' || line[0] == b'\t' {
            return Err(malformed("a folded header line"));
        }
        // ISO-8859-1, as Python's `http.client` reads header bytes: one character per byte
        let text: String = line.iter().map(|&b| char::from(b)).collect();
        let Some((name, value)) = text.split_once(':') else {
            return Err(malformed("a header line without a colon"));
        };
        if !is_token(name) {
            return Err(malformed("a header name is not a token"));
        }
        headers.push((
            name.to_ascii_lowercase(),
            value.trim_matches([' ', '\t']).to_owned(),
        ));
    }
}

fn header_values<'a>(headers: &'a [(String, String)], name: &str) -> Vec<&'a str> {
    headers
        .iter()
        .filter(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
        .collect()
}

async fn read_chunked<R: AsyncBufReadExt + Unpin>(
    rd: &mut R,
    cfg: &ClientConfig,
) -> Result<Vec<u8>, ClientError> {
    let mut body = Vec::new();
    loop {
        let Some(line) = read_line(rd, cfg.max_head).await? else {
            return Err(ClientError::Reset("closed inside a chunked body".into()));
        };
        let line = String::from_utf8_lossy(&line).into_owned();
        let size_text = line.split(';').next().unwrap_or("").trim();
        let size = u64::from_str_radix(size_text, 16)
            .map_err(|_| ClientError::Malformed("a chunk size is not hex".into()))?;
        if size == 0 {
            // trailers, up to the empty line, counted like headers
            let mut trailers = 0;
            loop {
                match read_line(rd, cfg.max_head).await? {
                    Some(t) if !t.is_empty() => {
                        trailers += 1;
                        if trailers > cfg.max_headers {
                            return Err(ClientError::Malformed("too many trailers".into()));
                        }
                    }
                    _ => return Ok(body),
                }
            }
        }
        if size > (cfg.max_body - body.len()) as u64 {
            return Err(ClientError::Malformed("the body is over the limit".into()));
        }
        let start = body.len();
        body.resize(start + usize::try_from(size).unwrap_or(usize::MAX), 0);
        rd.read_exact(&mut body[start..])
            .await
            .map_err(|e| ClientError::Reset(format!("a chunk is cut short: {e}")))?;
        let mut crlf = [0u8; 2];
        rd.read_exact(&mut crlf)
            .await
            .map_err(|e| ClientError::Reset(format!("a chunk has no end: {e}")))?;
        if &crlf != b"\r\n" {
            return Err(ClientError::Malformed(
                "a chunk does not end with CRLF".into(),
            ));
        }
    }
}

async fn read_response<R: AsyncBufReadExt + Unpin>(
    rd: &mut R,
    method: &str,
    cfg: &ClientConfig,
) -> Result<HttpResponse, ClientError> {
    // every 1xx but 101 is interim and skipped (Python's client skips only 100)
    let (status, headers) = loop {
        let (status, headers) = read_head(rd, cfg).await?;
        if !(100..200).contains(&status) || status == 101 {
            break (status, headers);
        }
    };
    let no_body = method.eq_ignore_ascii_case("HEAD") || matches!(status, 204 | 304 | 101);
    if no_body {
        return Ok(HttpResponse {
            status,
            headers,
            body: Vec::new(),
        });
    }
    let encodings = header_values(&headers, "transfer-encoding");
    let body = if encodings
        .iter()
        .any(|v| v.to_ascii_lowercase().contains("chunked"))
    {
        read_chunked(rd, cfg).await?
    } else {
        let mut lengths = header_values(&headers, "content-length")
            .into_iter()
            .flat_map(|v| v.split(','))
            .map(|v| v.trim().parse::<u64>());
        match lengths.next() {
            Some(first) => {
                let first =
                    first.map_err(|_| ClientError::Malformed("bad Content-Length".into()))?;
                for other in lengths {
                    if other.ok() != Some(first) {
                        return Err(ClientError::Malformed("conflicting Content-Length".into()));
                    }
                }
                if first > cfg.max_body as u64 {
                    return Err(ClientError::Malformed("the body is over the limit".into()));
                }
                let mut body = vec![0u8; usize::try_from(first).unwrap_or(usize::MAX)];
                rd.read_exact(&mut body)
                    .await
                    .map_err(|e| ClientError::Reset(format!("the body is cut short: {e}")))?;
                body
            }
            None => {
                let mut body = Vec::new();
                (&mut *rd)
                    .take(cfg.max_body as u64 + 1)
                    .read_to_end(&mut body)
                    .await
                    .map_err(|e| ClientError::Reset(e.to_string()))?;
                if body.len() > cfg.max_body {
                    return Err(ClientError::Malformed("the body is over the limit".into()));
                }
                body
            }
        }
    };
    Ok(HttpResponse {
        status,
        headers,
        body,
    })
}

async fn exchange(
    addr: &str,
    bytes: &[u8],
    method: &str,
    cfg: &ClientConfig,
) -> Result<HttpResponse, ClientError> {
    let stream = TcpStream::connect(addr)
        .await
        .map_err(|e| ClientError::Refused(e.to_string()))?;
    let (rd, mut wr) = stream.into_split();
    // a server may answer (a 401) and close before it has read the body: still read the answer
    let written = wr.write_all(bytes).await;
    let mut rd = BufReader::new(rd);
    match read_response(&mut rd, method, cfg).await {
        Ok(response) => Ok(response),
        Err(e) => match written {
            Err(w) => Err(ClientError::Reset(format!(
                "the request could not be written: {w}"
            ))),
            Ok(()) => Err(e),
        },
    }
}

/// Sends one request to `addr` (`host:port`) and reads the whole response.
pub async fn send(
    addr: &str,
    req: &HttpRequest,
    cfg: &ClientConfig,
) -> Result<HttpResponse, ClientError> {
    let bytes = encode(req)?;
    tokio::time::timeout(cfg.timeout, exchange(addr, &bytes, &req.method, cfg))
        .await
        .map_err(|_| ClientError::Timeout)?
}

impl From<ClientError> for crate::outcome::Outcome {
    /// A transport failure is a failed step, never a difference and never a deferral.
    fn from(e: ClientError) -> Self {
        crate::outcome::Outcome::Failed(e.to_string())
    }
}

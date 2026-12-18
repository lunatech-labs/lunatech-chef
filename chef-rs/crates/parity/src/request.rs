//! The bytes of a step's request, built the way the capture's client built them (`capture.py`:
//! `Http.call` through urllib for steps 1-129, `raw_case` through `http.client` for the raw
//! steps), from the scenario, the labels and what the manifest says.

use std::sync::LazyLock;

use regex::Regex;

use crate::client::HttpRequest;
use crate::labels::{Labels, Unbound};
use crate::manifest::{BodyEncoding, PathTransform, SlackSigning, StepMeta};
use crate::scenario::{Body, Step};
use crate::slack;

#[allow(clippy::expect_used)] // a constant pattern: a failure to compile is found by the first test
static UUID_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}")
        .expect("UUID pattern")
});

/// What a request needs that the golden does not hold.
pub struct BuildContext<'a> {
    /// `host:port`, for the `Host` header.
    pub host: &'a str,
    /// A bearer token for the step's actor; `None` for an anonymous step.
    pub token: Option<&'a str>,
    pub slack: &'a SlackSigning,
    /// The instant, in Unix seconds, that the service under test reads from **its** clock. A
    /// service on a pinned clock needs a pinned instant here, or a valid signature is stale.
    pub now: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildError {
    /// An observe step has no request.
    NoRequest,
    Unbound(Unbound),
    /// A `<computed>` header that nothing computes.
    Computed(String),
    Slack(String),
}

impl std::fmt::Display for BuildError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BuildError::NoRequest => f.write_str("an observe step has no request"),
            BuildError::Unbound(u) => u.fmt(f),
            BuildError::Computed(h) => {
                write!(f, "header {h} is <computed> and nothing computes it")
            }
            BuildError::Slack(e) => write!(f, "slack signing: {e}"),
        }
    }
}

impl From<Unbound> for BuildError {
    fn from(u: Unbound) -> Self {
        BuildError::Unbound(u)
    }
}

fn has(headers: &[(String, String)], name: &str) -> bool {
    headers.iter().any(|(n, _)| n.eq_ignore_ascii_case(name))
}

/// `path_transform: encode-dash-in-uuid`: every `-` of a UUID in the path is sent as `%2D`
/// (step 159).
fn encode_dash_in_uuid(path: &str) -> String {
    UUID_RE
        .replace_all(path, |c: &regex::Captures<'_>| c[0].replace('-', "%2D"))
        .into_owned()
}

/// Builds the request of `step`. Two styles, chosen by the input: one with a `rawBodyLatin1` key
/// went through `http.client` (`raw_case`); every other through urllib (`case`, `cors_case`).
pub fn build(
    step: &Step,
    meta: &StepMeta,
    labels: &Labels,
    ctx: &BuildContext<'_>,
) -> Result<HttpRequest, BuildError> {
    let req = step.request.as_ref().ok_or(BuildError::NoRequest)?;
    let raw_style = step.input_raw.get("rawBodyLatin1").is_some();

    let mut target = labels.resolve_text(&req.path)?;
    if meta.path_transform == Some(PathTransform::EncodeDashInUuid) {
        target = encode_dash_in_uuid(&target);
    }

    let body: Option<Vec<u8>> = match &req.body {
        Body::None => None,
        Body::Json(v) => Some(
            serde_json::to_vec(&labels.resolve(v)?)
                .map_err(|e| BuildError::Slack(e.to_string()))?,
        ),
        Body::Text(t) => {
            let resolved = labels.resolve_text(t)?;
            let wire = if meta.body_encoding == Some(BodyEncoding::SlackPayload) {
                slack::wire_body(&resolved)
            } else {
                resolved
            };
            Some(wire.into_bytes())
        }
        // `rawBodyLatin1` holds no label and no relative date (checked over the golden)
        Body::Bytes(b) => Some(b.clone()),
    };

    let mut headers: Vec<(String, String)> = Vec::new();
    let mut signed: Option<slack::Signed> = None;
    for (name, value) in &req.headers {
        if name.eq_ignore_ascii_case("content-length") {
            continue; // recomputed from the bytes
        }
        if value == "<computed>" {
            let lower = name.to_ascii_lowercase();
            let (Some(variant), true) = (meta.slack, lower.starts_with("x-slack-")) else {
                return Err(BuildError::Computed(name.clone()));
            };
            if signed.is_none() {
                signed = Some(
                    slack::sign(ctx.slack, variant, body.as_deref().unwrap_or(&[]), ctx.now)
                        .map_err(BuildError::Slack)?,
                );
            }
            let Some(s) = &signed else {
                return Err(BuildError::Computed(name.clone()));
            };
            let value = match lower.as_str() {
                "x-slack-request-timestamp" => s.timestamp.clone(),
                "x-slack-signature" => s.signature.clone(),
                _ => return Err(BuildError::Computed(name.clone())),
            };
            headers.push((name.clone(), value));
        } else {
            headers.push((name.clone(), labels.resolve_text(value)?));
        }
    }
    headers.push(("Host".into(), ctx.host.to_owned()));
    if let Some(token) = ctx.token {
        headers.push(("Authorization".into(), format!("Bearer {token}")));
    }
    if matches!(req.body, Body::Json(_)) && !has(&headers, "content-type") {
        headers.push(("Content-Type".into(), "application/json".into()));
    }
    if !raw_style {
        headers.push(("Accept-Encoding".into(), "identity".into()));
    }
    headers.push(("Connection".into(), "close".into()));
    match (&body, raw_style) {
        (Some(b), _) => headers.push(("Content-Length".into(), b.len().to_string())),
        // urllib sends `Content-Length: 0` for a POST, PUT or PATCH with no body
        (None, false) if matches!(req.method.as_str(), "POST" | "PUT" | "PATCH") => {
            headers.push(("Content-Length".into(), "0".into()));
        }
        (None, _) => {}
    }
    Ok(HttpRequest {
        method: req.method.clone(),
        target,
        headers,
        body,
    })
}

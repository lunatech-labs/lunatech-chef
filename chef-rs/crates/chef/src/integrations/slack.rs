//! The three Slack calls of the reminder job (`slackbot/SlackApiClient.kt:52-102`), over `reqwest`:
//! a form POST to `<base>/<method>` with `Authorization: Bearer <token>`. The base URL is a setting
//! (IMP-1-11: a test seam, so that a fake Slack can stand in for `https://slack.com/api`). The body
//! of the answer is read whatever the HTTP status, as the legacy's `bodyAsText()` does; what is
//! read from it follows Jackson with the Kotlin module: a required field that is missing, or a
//! `null` for a non-null one, is an exception; `ok: false` is logged and answers empty, null or
//! false.

use std::time::Duration;

use serde_json::Value;
use tracing::error;

use crate::domain::BoxFuture;
use crate::domain::slack::{SlackApi, SlackError, SlackUser};

/// A call that never answers must not hold the job for ever (the legacy's Apache client has its
/// own limits; the value is not observable in the golden).
const TIMEOUT: Duration = Duration::from_secs(30);

pub struct SlackClient {
    token: String,
    base_url: String,
    client: reqwest::Client,
}

impl SlackClient {
    /// The legacy's client does not follow redirects of a POST and reads no proxy from the
    /// environment; this one does neither.
    pub fn new(token: &str, base_url: &str) -> Result<SlackClient, SlackError> {
        let client = reqwest::Client::builder()
            .timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .build()
            .map_err(|e| SlackError(e.to_string()))?;
        Ok(SlackClient {
            token: token.to_owned(),
            base_url: base_url.to_owned(),
            client,
        })
    }

    /// `call(method, fields)`: the answer's text, parsed as JSON the way Jackson's `readValue` does
    /// (the first value; what follows it is ignored).
    async fn call(&self, method: &str, fields: &[(&str, &str)]) -> Result<Value, SlackError> {
        let body = fields
            .iter()
            .map(|(k, v)| format!("{}={}", form_encode(k), form_encode(v)))
            .collect::<Vec<_>>()
            .join("&");
        let answer = self
            .client
            .post(format!("{}/{method}", self.base_url))
            .bearer_auth(&self.token)
            .header(
                "Content-Type",
                "application/x-www-form-urlencoded; charset=UTF-8",
            )
            .body(body)
            .send()
            .await
            .map_err(|e| SlackError(e.to_string()))?
            .text()
            .await
            .map_err(|e| SlackError(e.to_string()))?;
        serde_json::Deserializer::from_str(&answer)
            .into_iter::<Value>()
            .next()
            .ok_or_else(|| SlackError("No content to map due to end-of-input".into()))?
            .map_err(|e| SlackError(e.to_string()))
    }
}

/// Ktor's `encodeURLParameter(spaceToPlus = true)` (`Codecs.kt`, used by `formUrlEncode`): a space
/// is `+`, `A-Za-z0-9-._~` stay, everything else is `%XX` in upper case (`*` included).
fn form_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') => {
                out.push(char::from(b));
            }
            b' ' => out.push('+'),
            b => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn fail(what: &str) -> SlackError {
    SlackError(format!("Cannot deserialize the Slack answer: {what}"))
}

/// The root of an answer: an object (a `null`, a list or a scalar is an exception), whose `error`
/// (`String?`) is read whatever `ok` says.
fn root(v: &Value) -> Result<&serde_json::Map<String, Value>, SlackError> {
    let object = v
        .as_object()
        .ok_or_else(|| fail("the answer is not an object"))?;
    string_opt(object.get("error"))?;
    Ok(object)
}

/// `ok: Boolean` (a primitive: missing and `null` are `false`; an integer is `!= 0`; the text
/// `true` or `false` in any of Jackson's three spellings; anything else is an exception).
fn ok_of(object: &serde_json::Map<String, Value>) -> Result<bool, SlackError> {
    match object.get("ok") {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(Value::Number(n)) if n.is_i64() || n.is_u64() => Ok(n.as_i64() != Some(0)),
        Some(Value::String(s)) => match s.as_str() {
            "true" | "True" | "TRUE" => Ok(true),
            "false" | "False" | "FALSE" => Ok(false),
            _ => Err(fail("`ok` is not a boolean")),
        },
        Some(_) => Err(fail("`ok` is not a boolean")),
    }
}

/// An optional `String?` field: missing or `null` is `None`; a scalar is its text.
fn string_opt(v: Option<&Value>) -> Result<Option<String>, SlackError> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(Value::Number(n)) => Ok(Some(n.to_string())),
        Some(Value::Bool(b)) => Ok(Some(b.to_string())),
        Some(_) => Err(fail("a string was expected")),
    }
}

/// `deleted: Boolean = false`: missing and `null` are `false`; a number is `!= 0`; `"true"`.
fn deleted_of(v: Option<&Value>) -> Result<bool, SlackError> {
    match v {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(Value::Number(n)) if n.is_i64() || n.is_u64() => Ok(n.as_i64() != Some(0)),
        Some(Value::String(s)) if matches!(s.as_str(), "true" | "True" | "TRUE") => Ok(true),
        Some(Value::String(s)) if matches!(s.as_str(), "false" | "False" | "FALSE") => Ok(false),
        Some(_) => Err(fail("`deleted` is not a boolean")),
    }
}

fn member(v: &Value) -> Result<SlackUser, SlackError> {
    let object = v
        .as_object()
        .ok_or_else(|| fail("a member is not an object"))?;
    let id = string_opt(object.get("id"))?.ok_or_else(|| fail("a member without an id"))?;
    let deleted = deleted_of(object.get("deleted"))?;
    let email = match object.get("profile") {
        None => None,
        Some(Value::Object(p)) => string_opt(p.get("email"))?,
        Some(_) => return Err(fail("`profile` is not an object")),
    };
    Ok(SlackUser { id, deleted, email })
}

impl SlackApi for SlackClient {
    fn users_list(&self) -> BoxFuture<'_, Result<Vec<SlackUser>, SlackError>> {
        Box::pin(async move {
            let v = self.call("users.list", &[]).await?;
            let object = root(&v)?;
            if !ok_of(object)? {
                error!(
                    "Slack users.list failed: {}",
                    string_opt(object.get("error"))?.unwrap_or_default()
                );
                return Ok(Vec::new());
            }
            match object.get("members") {
                None => Ok(Vec::new()),
                Some(Value::Array(members)) => members.iter().map(member).collect(),
                Some(_) => Err(fail("`members` is not a list")),
            }
        })
    }

    fn open_conversation<'a>(
        &'a self,
        user_id: &'a str,
    ) -> BoxFuture<'a, Result<Option<String>, SlackError>> {
        Box::pin(async move {
            let v = self
                .call("conversations.open", &[("users", user_id)])
                .await?;
            let object = root(&v)?;
            if !ok_of(object)? {
                error!(
                    "Slack conversations.open failed for {user_id}: {}",
                    string_opt(object.get("error"))?.unwrap_or_default()
                );
                return Ok(None);
            }
            match object.get("channel") {
                None | Some(Value::Null) => Ok(None),
                Some(Value::Object(c)) => string_opt(c.get("id")),
                Some(_) => Err(fail("`channel` is not an object")),
            }
        })
    }

    fn post_message<'a>(
        &'a self,
        channel: &'a str,
        text: &'a str,
        attachments_json: &'a str,
    ) -> BoxFuture<'a, Result<bool, SlackError>> {
        Box::pin(async move {
            let v = self
                .call(
                    "chat.postMessage",
                    &[
                        ("channel", channel),
                        ("text", text),
                        ("attachments", attachments_json),
                    ],
                )
                .await?;
            let object = root(&v)?;
            let ok = ok_of(object)?;
            if !ok {
                error!(
                    "Slack chat.postMessage failed for channel {channel}: {}",
                    string_opt(object.get("error"))?.unwrap_or_default()
                );
            }
            Ok(ok)
        })
    }
}

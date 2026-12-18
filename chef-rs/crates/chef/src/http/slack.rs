//! `routes/SlackInteraction.kt`: `POST /slack`, the click of a reminder's button. Not behind
//! `authenticate`: the request is signed with the app's signing secret (E-03, I-03).
//!
//! The order of the legacy, kept: the body as text, the signature (any failure is a **401 with no
//! body**), then **everything else answers 200 with a text**: `payload` from the form, the JSON of
//! the payload, the `decision` action's value (`<attendance uuid>_<true|false>`), the update (one
//! row), and the reply by the click and the callback id. Any exception, the database's included,
//! is the error text. `tests/fixtures/jvm/oracle-slack.jsh` runs the legacy's own signature check,
//! form parsing and Jackson reading for the forms below.

use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::post;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use uuid::Uuid;

use super::decode::{decode_component, java_utf8_lossy, kotlin_to_long_or_null, to_uuid_or_null};
use super::errors::{empty, text};
use super::json::{Json, Source, parse_root};
use super::readers::read_string;
use crate::AppState;
use crate::domain::slack::{ACTION_NAME, error_response, reply};
use crate::store;

const SIGNATURE_VERSION: &str = "v0";
const MAX_TIMESTAMP_SKEW_SECONDS: i64 = 300;

/// `checkSlackSignature` (`SlackInteraction.kt:70-92`): valid only with a configured secret, both
/// headers, a timestamp `toLongOrNull` reads within 300 seconds of `now` (Kotlin's `abs` of the
/// difference, which does not abs `Long.MIN_VALUE`), and `v0=` + the lower-case hex HMAC-SHA256 of
/// `v0:<timestamp as sent>:<body>` equal, byte for byte, to the header.
pub fn signature_valid(
    secret: &str,
    timestamp: Option<&str>,
    body: &str,
    signature: Option<&str>,
    now: i64,
) -> bool {
    if secret.is_empty() {
        return false;
    }
    let (Some(timestamp), Some(signature)) = (timestamp, signature) else {
        return false;
    };
    let Some(requested) = kotlin_to_long_or_null(timestamp) else {
        return false;
    };
    // Kotlin's `abs(Long)` wraps for `Long.MIN_VALUE`, which is then not "greater than 300"
    if now.wrapping_sub(requested).wrapping_abs() > MAX_TIMESTAMP_SKEW_SECONDS {
        return false;
    }
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(format!("{SIGNATURE_VERSION}:{timestamp}:{body}").as_bytes());
    let digest = mac.finalize().into_bytes();
    let computed = format!(
        "{SIGNATURE_VERSION}={}",
        digest
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    constant_time_eq(computed.as_bytes(), signature.as_bytes())
}

/// `MessageDigest.isEqual`: false for different lengths, else every byte compared.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Ktor `parseUrlEncodedParameters()["payload"]` (`SlackInteraction.kt:130`; JDK-independent,
/// proven by the oracle): `&` separates into at most 1000 parts (the 1000th is the whole remainder,
/// `&` included; an empty part adds nothing), the name is up to the first `=` (a part without one has the value `""`), names
/// and values are percent-decoded with `+` kept, names match without ASCII case, the first value
/// wins. A bad escape is an exception (`Err`).
pub fn payload_param(body: &str) -> Result<Option<String>, Unusable> {
    // Ktor splits at `&` with a limit: the last of the 1000 parts is the whole remainder
    const LIMIT: usize = 1000;
    let chars: Vec<char> = body.chars().collect();
    let mut found: Option<String> = None;
    let (mut name_start, mut equal, mut count) = (0usize, None::<usize>, 0usize);
    let mut add = |start: usize, eq: Option<usize>, end: usize| -> Result<(), Unusable> {
        if start == end {
            return Ok(());
        }
        let name_end = eq.unwrap_or(end);
        let name = decode_component(&chars[start..name_end], false).map_err(|_| Unusable)?;
        let value = match eq {
            Some(e) => decode_component(&chars[e + 1..end], false).map_err(|_| Unusable)?,
            None => String::new(),
        };
        if found.is_none() && name.eq_ignore_ascii_case("payload") {
            found = Some(value);
        }
        Ok(())
    };
    for (i, c) in chars.iter().enumerate() {
        match c {
            '&' if count + 1 < LIMIT => {
                add(name_start, equal, i)?;
                name_start = i + 1;
                equal = None;
                count += 1;
            }
            '=' if equal.is_none() => equal = Some(i),
            _ => {}
        }
    }
    add(name_start, equal, chars.len())?;
    Ok(found)
}

/// Any exception of the legacy's `try`: the reply is the error text, whatever it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unusable;

/// One `SlackInteractionAction`; `None` in the list is a JSON `null` element.
type Action = Option<(Option<String>, Option<String>)>;

/// Jackson's `readValue<SlackInteractionPayload>` (`SlackInteraction.kt:27-37`): an object
/// (unknown fields ignored, the last of a repeated key wins) with `callback_id: String?` and
/// `actions: List<action>` (absent: empty; `null`: an exception; elements `null` or objects of two
/// `String?` fields, scalars coerced as U-00d's readers do). `Err` is any exception.
pub fn read_payload(raw: &str) -> Result<(Option<String>, Vec<Action>), Unusable> {
    // a string source does not skip a byte order mark (`parse_root` does for bytes)
    if raw.starts_with('\u{feff}') {
        return Err(Unusable);
    }
    let Json::Object(fields) = parse_root(raw.as_bytes(), Source::Bytes).map_err(|_| Unusable)?
    else {
        return Err(Unusable);
    };
    let last = |name: &str| fields.iter().rev().find(|(k, _)| k == name).map(|(_, v)| v);
    let callback_id = match last("callback_id") {
        Some(v) => read_string(v).map_err(|_| Unusable)?,
        None => None,
    };
    let actions = match last("actions") {
        None => Vec::new(),
        Some(Json::Array(items)) => items
            .iter()
            .map(|item| match item {
                Json::Null => Ok(None),
                Json::Object(f) => {
                    let field = |name: &str| -> Result<Option<String>, Unusable> {
                        match f.iter().rev().find(|(k, _)| k == name) {
                            Some((_, v)) => read_string(v).map_err(|_| Unusable),
                            None => Ok(None),
                        }
                    };
                    Ok(Some((field("name")?, field("value")?)))
                }
                _ => Err(Unusable),
            })
            .collect::<Result<_, _>>()?,
        Some(_) => return Err(Unusable),
    };
    Ok((callback_id, actions))
}

/// `value.split("_")` with exactly two parts, the first a UUID (`toUUIDOrNull`), the second
/// `toBooleanStrictOrNull` (`SlackInteraction.kt:137-145`).
pub fn parse_decision(value: &str) -> Option<(Uuid, bool)> {
    let mut parts = value.split('_');
    let (first, second, rest) = (parts.next()?, parts.next()?, parts.next());
    if rest.is_some() {
        return None;
    }
    let attending = match second {
        "true" => true,
        "false" => false,
        _ => return None,
    };
    Some((to_uuid_or_null(Some(first))?, attending))
}

/// `call.respondText(body)`: a 200 `text/plain; charset=UTF-8`. Every failure after the signature
/// is the error text through this.
fn ack(body: String) -> Response {
    text(StatusCode::OK, body)
}

async fn slack(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    let slackbot = &state.config.slackbot;
    let url = slackbot.public_url.as_str();
    let error_ack = || ack(error_response(url));
    let raw = java_utf8_lossy(&body);
    let header = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    if !signature_valid(
        &slackbot.signing_secret,
        header("X-Slack-Request-Timestamp"),
        &raw,
        header("X-Slack-Signature"),
        state.clock.now().timestamp(),
    ) {
        tracing::warn!("Rejected Slack interaction");
        return empty(StatusCode::UNAUTHORIZED);
    }
    let Ok(Some(payload)) = payload_param(&raw) else {
        tracing::error!("Slack interaction without a usable payload parameter");
        return error_ack();
    };
    let Ok((callback_id, actions)) = read_payload(&payload) else {
        tracing::error!("Error processing Slack interaction");
        return error_ack();
    };
    // `actions.firstOrNull { it.name == "decision" }`: a `null` element met first is an exception
    let mut value = None;
    for action in &actions {
        let Some((name, v)) = action else {
            tracing::error!("Error processing Slack interaction");
            return error_ack();
        };
        if name.as_deref() == Some(ACTION_NAME) {
            value = v.as_deref();
            break;
        }
    }
    let Some((uuid, attending)) = value.and_then(parse_decision) else {
        tracing::error!("Slack interaction with unusable action value");
        return error_ack();
    };
    match store::attendances::update(&state.pool, uuid, attending).await {
        Ok(1) => ack(reply(attending, callback_id.as_deref(), url)),
        Ok(_) => {
            tracing::error!("Slack interaction could not update attendance {uuid}");
            error_ack()
        }
        Err(_) => {
            tracing::error!("Error processing Slack interaction: database error");
            error_ack()
        }
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/slack", post(slack))
}

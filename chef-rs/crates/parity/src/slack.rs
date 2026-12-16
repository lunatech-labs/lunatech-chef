//! Slack requests as the capture sent them (`capture.py:280-290`): the wire body and the
//! signature.

use std::fmt::Write as _;

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::manifest::{SlackSigning, SlackVariant};

/// Python's `urllib.parse.quote(s)` (safe `/`): the unreserved characters `A-Za-z0-9_.-~` and
/// `/` stay, every other byte of the UTF-8 text is `%XX` in upper case. A space is `%20`.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-' | b'~' | b'/') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// The body that goes on the wire: `payload=` and the JSON quoted. The golden holds the JSON
/// unquoted (`urllib.parse.unquote` at `capture.py:188`). A body without `payload=` (step 90,
/// `foo=bar`) goes as it is.
pub fn wire_body(raw: &str) -> String {
    match raw.strip_prefix("payload=") {
        Some(json) => format!("payload={}", quote(json)),
        None => raw.to_owned(),
    }
}

/// `v0=` and the lower-case hex HMAC-SHA256 of `v0:{timestamp}:{body}` under `secret`.
pub fn signature(secret: &str, timestamp: i64, body: &[u8]) -> Result<String, String> {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).map_err(|e| e.to_string())?;
    mac.update(format!("v0:{timestamp}:").as_bytes());
    mac.update(body);
    let digest = mac.finalize().into_bytes();
    let mut out = String::from("v0=");
    for b in digest.iter() {
        let _ = write!(out, "{b:02x}");
    }
    Ok(out)
}

/// The two Slack headers of a step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signed {
    pub timestamp: String,
    pub signature: String,
}

/// Signs `body` for one of the capture's variants. `now` is the instant the **service under
/// test** reads from its own clock (a pinned clock gives a pinned `now`); `stale-timestamp` is
/// `stale_seconds` before it, `wrong-secret` signs with the wrong secret.
pub fn sign(
    cfg: &SlackSigning,
    variant: SlackVariant,
    body: &[u8],
    now: i64,
) -> Result<Signed, String> {
    let (secret, timestamp) = match variant {
        SlackVariant::Valid => (&cfg.secret, now),
        SlackVariant::WrongSecret => (&cfg.wrong_secret, now),
        SlackVariant::StaleTimestamp => (&cfg.secret, now - i64::from(cfg.stale_seconds)),
    };
    Ok(Signed {
        timestamp: timestamp.to_string(),
        signature: signature(secret, timestamp, body)?,
    })
}

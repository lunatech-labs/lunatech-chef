//! Token claim rules of the legacy (`auth/KeycloakAuth.kt`; java-jwt 4.6.2 `JsonNodeClaim`,
//! `JWTVerifier`), as pure functions over the signature-verified JSON claims.
//! The signature itself is checked by `integrations::keycloak`.

use serde_json::{Map, Value};

use super::BoxFuture;

/// Admin = this role of the `lunachef` client, in the flat `roles` claim (`AdminAuthorization.kt:18`).
pub const ADMIN_ROLE: &str = "admin";

/// The text of the 401 challenge (`KeycloakAuth.kt:72-74`).
pub const UNAUTHORIZED_TEXT: &str = "Token is not valid or has expired";

/// The text the Ktor engine answers when the JWK provider fails (`JWTAuth.kt:226`; the
/// `JwkException` is rethrown at `JWTUtils.kt:91-94`).
pub const PROVIDER_FAILED_TEXT: &str = "Failed to resolve a JWT signing key from the JWK provider";

pub type Claims = Map<String, Value>;

/// Why a token was not accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifyError {
    /// Invalid token: 401 with the challenge text.
    Rejected,
    /// The JWKS could not be fetched, parsed, or the refetch budget is spent: 500.
    ProviderFailed,
    /// An unexpected error inside verification (a JWKS member of the wrong JSON type: Java
    /// `ClassCastException`). Ktor's `validate` swallows it: 401 with no body.
    Errored,
}

/// Verifies a bearer token at `now` (Unix seconds from `Clock::now()`), returning its claims.
pub trait TokenVerifier: Send + Sync {
    fn verify<'a>(&'a self, token: &'a str, now: i64)
    -> BoxFuture<'a, Result<Claims, VerifyError>>;
}

/// java-jwt `asList(String)`: scalars are coerced to text, `null` to "null"; any array or object
/// element makes the whole claim unreadable, which the legacy turns into no roles
/// (`KeycloakAuth.kt:37-43`). A missing or non-array claim is no roles.
pub fn roles(claims: &Claims) -> Vec<String> {
    let Some(Value::Array(items)) = claims.get("roles") else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(items.len());
    for v in items {
        match v {
            Value::String(s) => out.push(s.clone()),
            Value::Number(n) => out.push(n.to_string()),
            Value::Bool(b) => out.push(b.to_string()),
            Value::Null => out.push("null".to_string()),
            Value::Array(_) | Value::Object(_) => return Vec::new(),
        }
    }
    out
}

/// `validateKeycloakToken` (`KeycloakAuth.kt:49-58`): the verified email and the admin flag, or
/// `None` when `email_verified` is not JSON `true` or `email` is not a JSON string.
pub fn identity(claims: &Claims) -> Option<(String, bool)> {
    if claims.get("email_verified") != Some(&Value::Bool(true)) {
        return None;
    }
    let Some(Value::String(email)) = claims.get("email") else {
        return None;
    };
    let is_admin = roles(claims).iter().any(|r| r == ADMIN_ROLE);
    Some((email.clone(), is_admin))
}

/// The largest second `java.time.Instant` can hold (`Instant.MAX`); java-jwt fails beyond it.
pub const INSTANT_MAX_SECOND: i64 = 31_556_889_864_403_199;
/// The smallest second `java.time.Instant` can hold (`Instant.MIN`).
pub const INSTANT_MIN_SECOND: i64 = -31_557_014_167_219_200;

/// A numeric date claim, as java-jwt reads it: an integral JSON number, or a float truncated
/// toward zero, within `Instant`'s range; anything else (string, bool, out of range) is invalid.
fn numeric_date(v: &Value) -> Result<Option<i64>, ()> {
    let in_range = |t: i64| (INSTANT_MIN_SECOND..=INSTANT_MAX_SECOND).contains(&t);
    match v {
        Value::Null => Ok(None),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                if in_range(i) { Ok(Some(i)) } else { Err(()) }
            } else if n.is_u64() {
                Err(())
            } else if let Some(f) = n.as_f64()
                && f.is_finite()
                && f.trunc().abs() <= INSTANT_MAX_SECOND as f64
            {
                Ok(Some(f.trunc() as i64))
            } else {
                Err(())
            }
        }
        _ => Err(()),
    }
}

/// Jackson's text for an audience element: strings as is, numbers and booleans as text.
fn audience_member(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// java-jwt `getStringOrArray`: scalars coerced to text, `null` elements skipped; an array or
/// object element fails the whole claim.
fn audience_members(items: &[Value]) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for v in items {
        match v {
            Value::Null => {}
            other => out.push(audience_member(other)?),
        }
    }
    Some(out)
}

/// java-jwt `JWT.decode` decode-time checks (`PayloadDeserializer`): `exp`/`nbf`/`iat` must be
/// numeric dates (or null); an `aud` array must hold scalars. An `aud` of any other type is read
/// as no audience at decode time (`getStringOrArray` returns null) and fails later, in
/// `claims_valid`.
pub fn decodable_payload(claims: &Claims) -> bool {
    let dates_ok = ["exp", "nbf", "iat"]
        .iter()
        .all(|n| claims.get(*n).map(numeric_date).unwrap_or(Ok(None)).is_ok());
    let aud_ok = match claims.get("aud") {
        Some(Value::Array(items)) => audience_members(items).is_some(),
        _ => true,
    };
    dates_ok && aud_ok
}

/// The checks java-jwt's verifier makes after the signature (`JWTVerifier.java:339-364`), with the
/// one accepted difference that `exp` is required (ADR-002 amendment 2):
/// `iss` a string equal to `issuer`; `aud` (string, or array of scalars) containing `client_id`;
/// `exp` present and `now < exp`; `nbf` and `iat`, when present, not after `now`.
pub fn claims_valid(claims: &Claims, issuer: &str, client_id: &str, now: i64) -> bool {
    match claims.get("iss") {
        Some(Value::String(iss)) if iss == issuer => {}
        _ => return false,
    }
    let audience_ok = match claims.get("aud") {
        Some(Value::String(a)) => a == client_id,
        Some(Value::Array(items)) if !items.is_empty() => {
            audience_members(items).is_some_and(|m| m.iter().any(|a| a == client_id))
        }
        _ => false,
    };
    if !audience_ok {
        return false;
    }
    let date = |name: &str| claims.get(name).map(numeric_date).unwrap_or(Ok(None));
    match date("exp") {
        Ok(Some(exp)) if now < exp => {}
        _ => return false,
    }
    for name in ["nbf", "iat"] {
        match date(name) {
            Ok(None) => {}
            Ok(Some(t)) if t <= now => {}
            _ => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn c(v: Value) -> Claims {
        v.as_object().cloned().unwrap_or_default()
    }

    const ISS: &str = "https://keycloak.example/realms/lunatech";
    const NOW: i64 = 1_765_700_000;

    fn good() -> Value {
        json!({"iss": ISS, "aud": "lunachef", "exp": NOW + 60, "email": "a@lunatech.nl", "email_verified": true})
    }

    fn with(k: &str, v: Value) -> Claims {
        let mut m = c(good());
        m.insert(k.to_string(), v);
        m
    }

    fn without(k: &str) -> Claims {
        let mut m = c(good());
        m.remove(k);
        m
    }

    // KeycloakAuthTest: identity and admin
    #[test]
    fn identity_rules() {
        assert_eq!(
            identity(&c(good())),
            Some(("a@lunatech.nl".to_string(), false))
        );
        assert_eq!(
            identity(&with("roles", json!(["admin"]))).map(|i| i.1),
            Some(true)
        );
        assert_eq!(
            identity(&with("roles", json!(["user"]))).map(|i| i.1),
            Some(false)
        );
        assert_eq!(identity(&with("email_verified", json!(false))), None);
        assert_eq!(identity(&with("email_verified", json!("true"))), None);
        assert_eq!(identity(&with("email_verified", json!(1))), None);
        assert_eq!(identity(&without("email_verified")), None);
        assert_eq!(identity(&without("email")), None);
        assert_eq!(identity(&with("email", json!(5))), None);
    }

    #[test]
    fn roles_coercion() {
        assert_eq!(
            roles(&with("roles", json!(["admin", "x"]))),
            vec!["admin", "x"]
        );
        assert!(roles(&without("roles")).is_empty());
        assert!(
            roles(&with("roles", json!("admin"))).is_empty(),
            "wrong type"
        );
        assert_eq!(
            roles(&with("roles", json!(["admin", 1, true, null]))),
            vec!["admin", "1", "true", "null"]
        );
        assert!(
            roles(&with("roles", json!(["admin", ["x"]]))).is_empty(),
            "nested array"
        );
        assert!(
            roles(&with("roles", json!(["admin", {"a": 1}]))).is_empty(),
            "nested object"
        );
    }

    #[test]
    fn issuer_and_audience() {
        assert!(claims_valid(&c(good()), ISS, "lunachef", NOW));
        assert!(!claims_valid(&without("iss"), ISS, "lunachef", NOW));
        assert!(!claims_valid(
            &with("iss", json!("https://evil.example")),
            ISS,
            "lunachef",
            NOW
        ));
        assert!(
            !claims_valid(&with("iss", json!([ISS])), ISS, "lunachef", NOW),
            "iss array"
        );
        assert!(!claims_valid(&with("iss", json!(5)), ISS, "lunachef", NOW));
        assert!(!claims_valid(&without("aud"), ISS, "lunachef", NOW));
        assert!(!claims_valid(
            &with("aud", json!("other-client")),
            ISS,
            "lunachef",
            NOW
        ));
        assert!(claims_valid(
            &with("aud", json!(["account", "lunachef"])),
            ISS,
            "lunachef",
            NOW
        ));
        assert!(claims_valid(
            &with("aud", json!([1, "lunachef"])),
            ISS,
            "lunachef",
            NOW
        ));
        assert!(!claims_valid(&with("aud", json!([])), ISS, "lunachef", NOW));
        assert!(!claims_valid(
            &with("aud", json!([{"a": 1}, "lunachef"])),
            ISS,
            "lunachef",
            NOW
        ));
        assert!(!claims_valid(
            &with("aud", json!({"a": "lunachef"})),
            ISS,
            "lunachef",
            NOW
        ));
    }

    #[test]
    fn time_claims() {
        assert!(
            !claims_valid(&with("exp", json!(NOW)), ISS, "lunachef", NOW),
            "exp == now is expired"
        );
        assert!(claims_valid(
            &with("exp", json!(NOW + 1)),
            ISS,
            "lunachef",
            NOW
        ));
        assert!(
            claims_valid(&with("exp", json!(NOW as f64 + 1.9)), ISS, "lunachef", NOW),
            "float truncated"
        );
        assert!(
            !claims_valid(&with("exp", json!(NOW as f64 + 0.9)), ISS, "lunachef", NOW),
            "truncates to now"
        );
        assert!(!claims_valid(
            &with("exp", json!("9999999999")),
            ISS,
            "lunachef",
            NOW
        ));
        assert!(
            !claims_valid(&with("exp", json!(null)), ISS, "lunachef", NOW),
            "exp required (accepted difference)"
        );
        assert!(
            !claims_valid(&without("exp"), ISS, "lunachef", NOW),
            "exp required (accepted difference)"
        );
        assert!(claims_valid(&with("nbf", json!(NOW)), ISS, "lunachef", NOW));
        assert!(!claims_valid(
            &with("nbf", json!(NOW + 1)),
            ISS,
            "lunachef",
            NOW
        ));
        assert!(claims_valid(&with("iat", json!(NOW)), ISS, "lunachef", NOW));
        assert!(!claims_valid(
            &with("iat", json!(NOW + 1)),
            ISS,
            "lunachef",
            NOW
        ));
        assert!(!claims_valid(
            &with("iat", json!("x")),
            ISS,
            "lunachef",
            NOW
        ));
        assert!(claims_valid(
            &with("iat", json!(null)),
            ISS,
            "lunachef",
            NOW
        ));
    }

    #[test]
    fn audience_nulls_and_instant_range() {
        assert!(
            claims_valid(
                &with("aud", json!([null, "lunachef"])),
                ISS,
                "lunachef",
                NOW
            ),
            "null elements skipped"
        );
        assert!(
            !claims_valid(
                &with("exp", json!(INSTANT_MAX_SECOND + 1)),
                ISS,
                "lunachef",
                NOW
            ),
            "beyond Instant.MAX"
        );
        assert!(claims_valid(
            &with("exp", json!(INSTANT_MAX_SECOND)),
            ISS,
            "lunachef",
            NOW
        ));
        assert!(!claims_valid(
            &with("exp", json!(u64::MAX)),
            ISS,
            "lunachef",
            NOW
        ));
        assert!(!claims_valid(
            &with("exp", json!(1e300)),
            ISS,
            "lunachef",
            NOW
        ));
        assert!(decodable_payload(&c(good())));
        assert!(!decodable_payload(&with("exp", json!("x"))));
        assert!(!decodable_payload(&with("aud", json!([{"a": 1}]))));
        assert!(decodable_payload(&with("aud", json!([null, "x"]))));
    }
}

//! Keycloak JWKS `TokenVerifier`: the legacy's java-jwt verifier behind Ktor's `jwt` provider and
//! jwks-rsa's `JwkProviderBuilder(url).cached(10, 24h).rateLimited(10, 1, MINUTES)`
//! (`Application.kt:109-113,205-211`).
//!
//! Order, as Ktor does it (`JWTUtils.kt:87-101`):
//! 1. decode the whole token (`JWT.decode`: header and payload, with java-jwt's decode-time checks
//!    on dates and `aud`): a malformed token is a rejection (401) and costs no bucket token;
//! 2. resolve the key by `kid` through the cache (`GuavaCachedJwkProvider(RateLimitedJwkProvider(
//!    UrlJwkProvider))`);
//! 3. verify the signature with jsonwebtoken (signature **only**), the algorithm taken from the JWK
//!    through Ktor's `makeAlgorithm` table (RS256/384/512, ES256/384; ES512 and RSA keys under 2048
//!    bits are an accepted difference) and equal to the header's;
//! 4. check the claims against the injected clock (`domain::auth::claims_valid`).
//!
//! Cache: up to 10 resolved keys by kid, 24 h after write, least-recently-used eviction. Concurrent
//! misses wait for one load (Guava `cache.get(key, loader)`). The fetched JWKS is kept and refetched
//! only for a kid it does not know. Every load takes a token from a bucket of 10 refilling 1 per
//! minute. Outcomes: empty bucket, fetch error (I/O, non-2xx, not JSON) or a key without `kty` is a
//! provider failure (500); a kid still unknown after the refetch, or no `keys`, is a rejection (401);
//! a JWKS member of the wrong JSON type is an error (Java `ClassCastException`, which Ktor's
//! `validate` turns into an empty 401). Failed lookups are not cached. No HTTP timeout: jwks-rsa's
//! builder sets none either. Cache age and the bucket use the monotonic `Instant` (not wall time).

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode};
use serde_json::{Map, Value};
use tracing::warn;

use crate::domain::BoxFuture;
use crate::domain::auth::{Claims, TokenVerifier, VerifyError, claims_valid, decodable_payload};

const CACHE_SIZE: usize = 10;
const CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const BUCKET_SIZE: f64 = 10.0;
const REFILL_EVERY: Duration = Duration::from_secs(60);
const NULL_KID: &str = "null-kid";

/// One public key of the JWKS, with the algorithm Ktor would use for it.
#[derive(Clone)]
struct ResolvedKey {
    alg: Option<Algorithm>,
    key: Option<DecodingKey>,
}

struct Jwk {
    kid: Option<String>,
    resolved: ResolvedKey,
}

struct Entry {
    key: ResolvedKey,
    written: Instant,
    used: Instant,
}

struct State {
    cache: HashMap<String, Entry>,
    jwks: Option<Vec<Jwk>>,
    tokens: f64,
    refilled: Instant,
    /// Number of loads finished so far, and the last failed one (key, sequence, error): callers
    /// that waited for a load of the same key get its failure, as Guava waiters get the loader's
    /// exception (`LocalCache.waitForValue`), instead of spending their own token.
    loads: u64,
    last_failure: Option<(String, u64, VerifyError)>,
}

pub struct KeycloakVerifier {
    jwks_url: String,
    issuer: String,
    client_id: String,
    client: reqwest::Client,
    state: Mutex<State>,
    /// Serialises cache loads, so concurrent misses wait for one load and spend one token.
    loading: tokio::sync::Mutex<()>,
}

fn lock(m: &Mutex<State>) -> MutexGuard<'_, State> {
    // The critical sections cannot leave the state half-changed; recover rather than turning
    // every later request into a 500.
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl KeycloakVerifier {
    pub fn new(jwks_url: &str, issuer: &str, client_id: &str) -> KeycloakVerifier {
        KeycloakVerifier {
            jwks_url: jwks_url.to_string(),
            issuer: issuer.to_string(),
            client_id: client_id.to_string(),
            client: reqwest::Client::new(),
            state: Mutex::new(State {
                cache: HashMap::new(),
                jwks: None,
                tokens: BUCKET_SIZE,
                refilled: Instant::now(),
                loads: 0,
                last_failure: None,
            }),
            loading: tokio::sync::Mutex::new(()),
        }
    }

    fn cached(&self, cache_key: &str) -> Option<ResolvedKey> {
        let mut st = lock(&self.state);
        let fresh = st
            .cache
            .get(cache_key)
            .is_some_and(|e| e.written.elapsed() < CACHE_TTL);
        if !fresh {
            st.cache.remove(cache_key);
            return None;
        }
        let e = st.cache.get_mut(cache_key)?;
        e.used = Instant::now();
        Some(e.key.clone())
    }

    /// The key for `kid`, as the legacy provider chain resolves it.
    async fn key_for(&self, kid: Option<&str>) -> Result<ResolvedKey, VerifyError> {
        let cache_key = kid.unwrap_or(NULL_KID).to_string();
        if let Some(k) = self.cached(&cache_key) {
            return Ok(k);
        }
        let seen = lock(&self.state).loads;
        let _load = self.loading.lock().await;
        if let Some(k) = self.cached(&cache_key) {
            return Ok(k); // loaded by a concurrent caller while this one waited
        }
        if let Some((key, seq, err)) = &lock(&self.state).last_failure
            && *key == cache_key
            && *seq > seen
        {
            return Err(err.clone()); // the load this caller waited for failed
        }
        let result = self.load(kid, &cache_key).await;
        let mut st = lock(&self.state);
        st.loads += 1;
        st.last_failure = match &result {
            Ok(_) => None,
            Err(e) => Some((cache_key, st.loads, e.clone())),
        };
        result
    }

    /// One cache load: a bucket token, then the kept JWKS, then a refetch.
    async fn load(&self, kid: Option<&str>, cache_key: &str) -> Result<ResolvedKey, VerifyError> {
        {
            let mut st = lock(&self.state);
            let refill = st.refilled.elapsed().as_secs_f64() / REFILL_EVERY.as_secs_f64();
            if refill >= 1.0 {
                st.tokens = (st.tokens + refill.floor()).min(BUCKET_SIZE);
                st.refilled += REFILL_EVERY * refill.floor() as u32;
            }
            if st.tokens < 1.0 {
                return Err(VerifyError::ProviderFailed);
            }
            st.tokens -= 1.0;
            if let Some(found) = st.jwks.as_ref().and_then(|j| find(j, kid)) {
                insert(&mut st.cache, cache_key.to_string(), found.clone());
                return Ok(found);
            }
        }
        let jwks = self.fetch().await?;
        let mut st = lock(&self.state);
        let found = find(&jwks, kid);
        // "No keys found" makes UrlJwkProvider keep its previous JWKS.
        if !jwks.is_empty() {
            st.jwks = Some(jwks);
        }
        match found {
            Some(key) => {
                insert(&mut st.cache, cache_key.to_string(), key.clone());
                Ok(key)
            }
            None => Err(VerifyError::Rejected),
        }
    }

    async fn fetch(&self) -> Result<Vec<Jwk>, VerifyError> {
        let res = self.client.get(&self.jwks_url).send().await.map_err(|e| {
            warn!("JWKS fetch failed: {e}");
            VerifyError::ProviderFailed
        })?;
        if !res.status().is_success() {
            warn!("JWKS fetch answered {}", res.status());
            return Err(VerifyError::ProviderFailed);
        }
        let body = res.bytes().await.map_err(|_| VerifyError::ProviderFailed)?;
        let doc: Value = serde_json::from_slice(&body).map_err(|_| {
            warn!("JWKS body is not JSON");
            VerifyError::ProviderFailed
        })?;
        parse_jwks(&doc)
    }
}

/// `UrlJwkProvider.getAll` / `Jwk.fromValues`:
/// - the body is read as a JSON object: anything else is a read error (provider failure, 500), and
///   a JSON `null` body is a `NullPointerException` (an error: empty 401);
/// - no `keys` (missing or null) means no key found (401);
/// - each key is cast in Java's order before the `kty` check: `kid`, `kty`, `alg`, `use`, `key_ops`,
///   `x5u`, `x5c`, `x5t`; a wrong JSON type is a `ClassCastException` (an error: empty 401);
/// - then a key without `kty` cannot be parsed (provider failure, 500).
///
/// `crv` is read later, only for EC keys, inside Ktor's `makeAlgorithm`, where a failure is caught
/// and becomes a plain rejection (`JWTUtils.kt:103-108`).
fn parse_jwks(doc: &Value) -> Result<Vec<Jwk>, VerifyError> {
    let obj = match doc {
        Value::Object(o) => o,
        Value::Null => return Err(VerifyError::Errored),
        _ => return Err(VerifyError::ProviderFailed),
    };
    let keys = match obj.get("keys") {
        None | Some(Value::Null) => return Ok(Vec::new()),
        Some(Value::Array(keys)) => keys,
        Some(_) => return Err(VerifyError::Errored),
    };
    let mut out = Vec::with_capacity(keys.len());
    for k in keys {
        let Some(obj) = k.as_object() else {
            return Err(VerifyError::Errored);
        };
        let text = |name: &str| -> Result<Option<&str>, VerifyError> {
            match obj.get(name) {
                None | Some(Value::Null) => Ok(None),
                Some(Value::String(s)) => Ok(Some(s.as_str())),
                Some(_) => Err(VerifyError::Errored),
            }
        };
        let list = |name: &str| -> Result<(), VerifyError> {
            match obj.get(name) {
                None | Some(Value::Null) | Some(Value::Array(_)) => Ok(()),
                Some(_) => Err(VerifyError::Errored),
            }
        };
        let kid = text("kid")?.map(str::to_string);
        let kty = text("kty")?;
        let alg = text("alg")?;
        text("use")?;
        list("key_ops")?;
        text("x5u")?;
        list("x5c")?;
        text("x5t")?;
        let Some(kty) = kty else {
            return Err(VerifyError::ProviderFailed); // "Failed to parse jwk from json"
        };
        let resolved = if kty == "EC" {
            match text("crv") {
                Ok(crv) => resolve(kty, alg, crv, &|n: &str| text(n).ok().flatten()),
                Err(_) => ResolvedKey {
                    alg: None,
                    key: None,
                }, // caught in makeAlgorithm: 401
            }
        } else {
            resolve(kty, alg, None, &|n: &str| text(n).ok().flatten())
        };
        out.push(Jwk { kid, resolved });
    }
    Ok(out)
}

/// The algorithm name of Ktor's `makeAlgorithm`: the JWK's `alg`, or a default from `kty`/`crv`.
fn algorithm_name<'a>(kty: &str, alg: Option<&'a str>, crv: Option<&str>) -> Option<&'a str> {
    match (alg, kty, crv) {
        (Some(a), _, _) => Some(a),
        (None, "RSA", _) => Some("RS256"),
        (None, "EC", Some("P-256")) => Some("ES256"),
        (None, "EC", Some("P-384")) => Some("ES384"),
        (None, "EC", Some("P-521")) => Some("ES512"),
        _ => None,
    }
}

fn supported(name: &str) -> Option<Algorithm> {
    match name {
        "RS256" => Some(Algorithm::RS256),
        "RS384" => Some(Algorithm::RS384),
        "RS512" => Some(Algorithm::RS512),
        "ES256" => Some(Algorithm::ES256),
        "ES384" => Some(Algorithm::ES384),
        _ => None, // ES512 (accepted difference), PS*, HS*, EdDSA, RSA-OAEP, ...
    }
}

fn resolve<'a>(
    kty: &str,
    alg: Option<&str>,
    crv: Option<&str>,
    text: &impl Fn(&str) -> Option<&'a str>,
) -> ResolvedKey {
    let alg = algorithm_name(kty, alg, crv).and_then(supported);
    let key = match (kty, alg) {
        ("RSA", Some(Algorithm::RS256 | Algorithm::RS384 | Algorithm::RS512)) => {
            match (text("n"), text("e")) {
                (Some(n), Some(e)) => DecodingKey::from_rsa_components(n, e).ok(),
                _ => None,
            }
        }
        ("EC", Some(Algorithm::ES256 | Algorithm::ES384)) => match (text("x"), text("y")) {
            (Some(x), Some(y)) => DecodingKey::from_ec_components(x, y).ok(),
            _ => None,
        },
        _ => None,
    };
    ResolvedKey { alg, key }
}

/// `UrlJwkProvider.get(kid)`: the key with that kid; a null kid matches only a single-key JWKS.
fn find(jwks: &[Jwk], kid: Option<&str>) -> Option<ResolvedKey> {
    match kid {
        Some(kid) => jwks
            .iter()
            .find(|k| k.kid.as_deref() == Some(kid))
            .map(|k| k.resolved.clone()),
        None if jwks.len() == 1 => jwks.first().map(|k| k.resolved.clone()),
        None => None,
    }
}

/// Inserts, evicting the least recently used entry when 10 are held (Guava `maximumSize`).
fn insert(cache: &mut HashMap<String, Entry>, kid: String, key: ResolvedKey) {
    if !cache.contains_key(&kid)
        && cache.len() >= CACHE_SIZE
        && let Some(lru) = cache
            .iter()
            .min_by_key(|(_, e)| e.used)
            .map(|(k, _)| k.clone())
    {
        cache.remove(&lru);
    }
    let now = Instant::now();
    cache.insert(
        kid,
        Entry {
            key,
            written: now,
            used: now,
        },
    );
}

/// `JWT.decode` (java-jwt `JWTDecoder`): three base64url parts, a JSON object header with an
/// `alg`, and a JSON object payload that passes `decodable_payload`.
fn decode_token(token: &str) -> Result<(String, Option<String>), VerifyError> {
    let mut parts = token.split('.');
    let (Some(h), Some(p), Some(_), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(VerifyError::Rejected);
    };
    let json = |part: &str| -> Result<Map<String, Value>, VerifyError> {
        let bytes = URL_SAFE_NO_PAD
            .decode(part)
            .map_err(|_| VerifyError::Rejected)?;
        match serde_json::from_slice::<Value>(&bytes) {
            Ok(Value::Object(m)) => Ok(m),
            _ => Err(VerifyError::Rejected),
        }
    };
    let header = json(h)?;
    let payload = json(p)?;
    if !decodable_payload(&payload) {
        return Err(VerifyError::Rejected);
    }
    // HeaderDeserializer.getString: `asText(null)` (strings as is, numbers and booleans as text,
    // containers as ""). A missing `alg` fails decoding.
    let as_text = |v: Option<&Value>| -> Option<String> {
        match v {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(Value::Number(n)) => Some(n.to_string()),
            Some(Value::Bool(b)) => Some(b.to_string()),
            Some(_) => Some(String::new()),
        }
    };
    let alg = as_text(header.get("alg")).ok_or(VerifyError::Rejected)?;
    let kid = as_text(header.get("kid"));
    Ok((alg, kid))
}

impl TokenVerifier for KeycloakVerifier {
    fn verify<'a>(
        &'a self,
        token: &'a str,
        now: i64,
    ) -> BoxFuture<'a, Result<Claims, VerifyError>> {
        Box::pin(async move {
            let (header_alg, kid) = decode_token(token)?;
            let resolved = self.key_for(kid.as_deref()).await?;
            let (Some(alg), Some(key)) = (resolved.alg, resolved.key) else {
                return Err(VerifyError::Rejected);
            };
            if supported(&header_alg) != Some(alg) {
                return Err(VerifyError::Rejected); // java-jwt AlgorithmMismatchException
            }
            let mut validation = Validation::new(alg);
            validation.leeway = 0;
            validation.validate_exp = false;
            validation.validate_nbf = false;
            validation.validate_aud = false;
            validation.required_spec_claims.clear();
            let data =
                decode::<Claims>(token, &key, &validation).map_err(|_| VerifyError::Rejected)?;
            if claims_valid(&data.claims, &self.issuer, &self.client_id, now) {
                Ok(data.claims)
            } else {
                Err(VerifyError::Rejected)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> ResolvedKey {
        ResolvedKey {
            alg: Some(Algorithm::RS256),
            key: None,
        }
    }

    #[test]
    fn eviction_is_least_recently_used() {
        let mut cache = HashMap::new();
        for i in 0..CACHE_SIZE {
            insert(&mut cache, format!("k{i}"), key());
        }
        // k0 is the oldest write but the most recently used: k1 is the least recently used.
        if let Some(e) = cache.get_mut("k0") {
            e.used = Instant::now() + Duration::from_secs(1);
        }
        insert(&mut cache, "new".into(), key());
        assert_eq!(cache.len(), CACHE_SIZE);
        assert!(cache.contains_key("k0"));
        assert!(!cache.contains_key("k1"));
        assert!(cache.contains_key("new"));
    }

    #[test]
    fn entries_expire_24h_after_write() {
        let v = KeycloakVerifier::new("http://127.0.0.1:1/certs", "i", "c");
        {
            let mut st = lock(&v.state);
            insert(&mut st.cache, "old".into(), key());
            insert(&mut st.cache, "fresh".into(), key());
            if let Some(e) = st.cache.get_mut("old")
                && let Some(t) = Instant::now().checked_sub(CACHE_TTL + Duration::from_secs(1))
            {
                e.written = t;
            }
        }
        assert!(v.cached("old").is_none(), "expired");
        assert!(v.cached("fresh").is_some());
    }

    #[test]
    fn jwks_document_shapes() {
        use serde_json::json;
        assert!(
            parse_jwks(&json!({})).is_ok_and(|k| k.is_empty()),
            "no keys: rejected later"
        );
        assert!(parse_jwks(&json!({"keys": null})).is_ok_and(|k| k.is_empty()));
        assert!(matches!(
            parse_jwks(&json!({"keys": [1]})),
            Err(VerifyError::Errored)
        ));
        assert!(matches!(
            parse_jwks(&json!({"keys": [{"kty": 1}]})),
            Err(VerifyError::Errored)
        ));
        assert!(matches!(
            parse_jwks(&json!({"keys": [{"kty": "RSA", "kid": 5}]})),
            Err(VerifyError::Errored)
        ));
        assert!(matches!(
            parse_jwks(&json!({"keys": [{"kid": "a"}]})),
            Err(VerifyError::ProviderFailed)
        ));
    }

    #[test]
    fn token_decoding_before_lookup() {
        use serde_json::json;
        let b = |v: Value| URL_SAFE_NO_PAD.encode(v.to_string());
        let h = b(json!({"alg": "RS256", "kid": "k"}));
        let ok = b(json!({"exp": 1}));
        assert_eq!(
            decode_token(&format!("{h}.{ok}.sig")),
            Ok(("RS256".into(), Some("k".into())))
        );
        assert_eq!(
            decode_token(&format!("{h}.{}.sig", b(json!({"exp": "x"})))),
            Err(VerifyError::Rejected)
        );
        assert_eq!(
            decode_token(&format!("{h}.{}.sig", b(json!({"aud": [{}]})))),
            Err(VerifyError::Rejected)
        );
        assert_eq!(
            decode_token(&format!("{h}.bm90LWpzb24.sig")),
            Err(VerifyError::Rejected)
        );
        assert_eq!(
            decode_token(&format!("{h}.{ok}")),
            Err(VerifyError::Rejected)
        );
        let coerced = b(json!({"alg": "RS256", "kid": 5}));
        assert_eq!(
            decode_token(&format!("{coerced}.{ok}.sig")),
            Ok(("RS256".into(), Some("5".into())))
        );
        assert_eq!(
            decode_token(&format!("{h}.{}.sig", b(json!({"aud": {"a": 1}})))),
            Ok(("RS256".into(), Some("k".into()))),
            "aud of any type decodes"
        );
        let none = b(json!({"alg": "none"}));
        assert_eq!(
            decode_token(&format!("{none}.{ok}.sig")),
            Ok(("none".into(), None)),
            "alg is free text"
        );
    }

    #[test]
    fn jwks_body_and_member_order() {
        use serde_json::json;
        assert!(
            matches!(parse_jwks(&json!([])), Err(VerifyError::ProviderFailed)),
            "not an object"
        );
        assert!(matches!(
            parse_jwks(&json!("x")),
            Err(VerifyError::ProviderFailed)
        ));
        assert!(
            matches!(parse_jwks(&Value::Null), Err(VerifyError::Errored)),
            "null body: NPE"
        );
        assert!(
            matches!(
                parse_jwks(&json!({"keys": [{"kid": 5}]})),
                Err(VerifyError::Errored)
            ),
            "cast before the kty check"
        );
        for member in [
            json!({"use": 1}),
            json!({"x5c": "x"}),
            json!({"key_ops": 1}),
            json!({"x5t": []}),
        ] {
            let mut k = json!({"kty": "RSA"});
            for (name, v) in member.as_object().into_iter().flatten() {
                k[name] = v.clone();
            }
            assert!(
                matches!(parse_jwks(&json!({"keys": [k]})), Err(VerifyError::Errored)),
                "{member}"
            );
        }
        assert!(
            parse_jwks(&json!({"keys": [{"kty": "RSA", "crv": 5}]})).is_ok(),
            "RSA never reads crv"
        );
        assert!(
            parse_jwks(&json!({"keys": [{"kty": "EC", "crv": 5}]}))
                .is_ok_and(|k| k[0].resolved.alg.is_none()),
            "EC with a bad crv: rejected later, with the challenge text"
        );
    }

    #[test]
    fn header_members_coerce_as_as_text() {
        use serde_json::json;
        let b = |v: Value| URL_SAFE_NO_PAD.encode(v.to_string());
        let ok = b(json!({"exp": 1}));
        let h = b(json!({"alg": "RS256", "kid": {"a": 1}}));
        assert_eq!(
            decode_token(&format!("{h}.{ok}.sig")),
            Ok(("RS256".into(), Some(String::new()))),
            "container -> \"\""
        );
        let h = b(json!({"alg": "RS256", "kid": true}));
        assert_eq!(
            decode_token(&format!("{h}.{ok}.sig")),
            Ok(("RS256".into(), Some("true".into())))
        );
        let h = b(json!({"kid": "k"}));
        assert_eq!(
            decode_token(&format!("{h}.{ok}.sig")),
            Err(VerifyError::Rejected),
            "alg required"
        );
    }
}

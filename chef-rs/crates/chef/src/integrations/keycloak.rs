//! Keycloak JWKS `TokenVerifier`: the legacy's java-jwt verifier behind Ktor's `jwt` provider and
//! jwks-rsa's `JwkProviderBuilder(url).cached(10, 24h).rateLimited(10, 1, MINUTES)`
//! (`Application.kt:109-113,205-211`).
//!
//! - jsonwebtoken checks the **signature only**; the claims are checked by
//!   `domain::auth::claims_valid` against the injected clock (ADR-002 amendment 2).
//! - The algorithm comes from the JWK, through Ktor's `makeAlgorithm` table (`JWTUtils.kt:24-52`):
//!   RS256/384/512 and ES256/384 (ES512 and RSA keys under 2048 bits cannot be verified here:
//!   an accepted difference). The token header must use that algorithm.
//! - Cache: up to 10 resolved keys by kid, 24 h after write; the fetched JWKS is kept and
//!   refetched only for a kid it does not know. Every cache miss takes a token from a bucket of
//!   10 refilling 1 per minute. An empty bucket, a fetch error (I/O, non-2xx, not JSON) or a key
//!   without `kty` is a provider failure (500); a kid still unknown after the refetch, or a JWKS
//!   with no keys, is a rejection (401). Failed lookups are not cached.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header};
use serde_json::Value;
use tracing::warn;

use crate::domain::BoxFuture;
use crate::domain::auth::{Claims, TokenVerifier, VerifyError, claims_valid};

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

struct State {
    cache: HashMap<String, (ResolvedKey, Instant)>,
    jwks: Option<Vec<Jwk>>,
    tokens: f64,
    refilled: Instant,
}

pub struct KeycloakVerifier {
    jwks_url: String,
    issuer: String,
    client_id: String,
    client: reqwest::Client,
    state: Mutex<State>,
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
            }),
        }
    }

    /// The key for `kid`, as `GuavaCachedJwkProvider(RateLimitedJwkProvider(UrlJwkProvider))`.
    async fn key_for(&self, kid: Option<&str>) -> Result<ResolvedKey, VerifyError> {
        let cache_key = kid.unwrap_or(NULL_KID).to_string();
        {
            let mut st = self.state.lock().map_err(|_| VerifyError::ProviderFailed)?;
            if let Some((key, at)) = st.cache.get(&cache_key)
                && at.elapsed() < CACHE_TTL
            {
                return Ok(key.clone());
            }
            st.cache.remove(&cache_key);
            // Rate limit: one token per cache miss, bucket of 10 refilling 1 per minute.
            let elapsed = st.refilled.elapsed();
            let refill = elapsed.as_secs_f64() / REFILL_EVERY.as_secs_f64();
            if refill >= 1.0 {
                st.tokens = (st.tokens + refill.floor()).min(BUCKET_SIZE);
                st.refilled += REFILL_EVERY * refill.floor() as u32;
            }
            if st.tokens < 1.0 {
                return Err(VerifyError::ProviderFailed);
            }
            st.tokens -= 1.0;
            // UrlJwkProvider keeps the JWKS and only refetches for a kid it does not know.
            if let Some(found) = st.jwks.as_ref().and_then(|j| find(j, kid)) {
                insert(&mut st.cache, cache_key, found.clone());
                return Ok(found);
            }
        }
        let jwks = self.fetch().await?;
        let mut st = self.state.lock().map_err(|_| VerifyError::ProviderFailed)?;
        let found = find(&jwks, kid);
        st.jwks = Some(jwks);
        match found {
            Some(key) => {
                insert(&mut st.cache, cache_key, key.clone());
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

/// `UrlJwkProvider.getAll`: `keys` must be an array of objects, each with a `kty`.
fn parse_jwks(doc: &Value) -> Result<Vec<Jwk>, VerifyError> {
    let Some(keys) = doc.get("keys").and_then(Value::as_array) else {
        return Err(VerifyError::ProviderFailed);
    };
    let mut out = Vec::with_capacity(keys.len());
    for k in keys {
        let Some(obj) = k.as_object() else {
            return Err(VerifyError::ProviderFailed);
        };
        let Some(kty) = obj.get("kty").and_then(Value::as_str) else {
            return Err(VerifyError::ProviderFailed); // "Failed to parse jwk from json"
        };
        let text = |name: &str| obj.get(name).and_then(Value::as_str);
        out.push(Jwk {
            kid: text("kid").map(str::to_string),
            resolved: resolve(kty, text("alg"), text("crv"), &text),
        });
    }
    Ok(out)
}

/// Ktor `makeAlgorithm`: the JWK's `alg`, or a default from `kty`/`crv`. Keys we cannot use
/// (unknown alg, ES512, bad components) resolve to `None`: their tokens are rejected.
fn resolve<'a>(
    kty: &str,
    alg: Option<&str>,
    crv: Option<&str>,
    text: &impl Fn(&str) -> Option<&'a str>,
) -> ResolvedKey {
    let alg = match (alg, kty, crv) {
        (Some("RS256"), _, _) | (None, "RSA", _) => Some(Algorithm::RS256),
        (Some("RS384"), _, _) => Some(Algorithm::RS384),
        (Some("RS512"), _, _) => Some(Algorithm::RS512),
        (Some("ES256"), _, _) | (None, "EC", Some("P-256")) => Some(Algorithm::ES256),
        (Some("ES384"), _, _) | (None, "EC", Some("P-384")) => Some(Algorithm::ES384),
        _ => None, // ES512 (accepted difference), PS*, HS*, EdDSA, RSA-OAEP, ...
    };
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

fn insert(cache: &mut HashMap<String, (ResolvedKey, Instant)>, kid: String, key: ResolvedKey) {
    if cache.len() >= CACHE_SIZE
        && let Some(oldest) = cache
            .iter()
            .min_by_key(|(_, (_, at))| *at)
            .map(|(k, _)| k.clone())
    {
        cache.remove(&oldest);
    }
    cache.insert(kid, (key, Instant::now()));
}

impl TokenVerifier for KeycloakVerifier {
    fn verify<'a>(
        &'a self,
        token: &'a str,
        now: i64,
    ) -> BoxFuture<'a, Result<Claims, VerifyError>> {
        Box::pin(async move {
            let header = decode_header(token).map_err(|_| VerifyError::Rejected)?;
            let resolved = self.key_for(header.kid.as_deref()).await?;
            let (Some(alg), Some(key)) = (resolved.alg, resolved.key) else {
                return Err(VerifyError::Rejected);
            };
            if header.alg != alg {
                return Err(VerifyError::Rejected);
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

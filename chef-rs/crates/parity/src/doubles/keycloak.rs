//! A fake Keycloak: a JWKS on port 0 and RS256 tokens per golden actor, minted per request from a
//! shared clock (`iat` = now, `exp` = now + 300). The claims are the ones `KeycloakAuth.kt:37-54`
//! reads: `iss`, `aud`, `exp`, `iat`, `email`, `email_verified`, `roles`.
//!
//! The key is U-00c's RSA-2048 test key (`chef/tests/fixtures/keys`), included from there so that
//! it exists once. It signs nothing outside the tests.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use jsonwebtoken::{Algorithm, EncodingKey, Header, encode};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

use super::clock::SharedClock;
use crate::replay::{BoxFuture, Tokens};

/// The realm of the capture (`capture.conf` `jwt.issuer`).
pub const ISSUER: &str = "http://localhost:58081/realms/lunatech";
pub const CLIENT_ID: &str = "lunachef";
pub const KEY_ID: &str = "rsa";

const RSA_DER: &[u8] = include_bytes!("../../../chef/tests/fixtures/keys/rsa2048.der");
const PUBLIC_JWKS: &str = include_str!("../../../chef/tests/fixtures/keys/jwk-public.json");

/// The realm's users of the capture: `(actor, email, email_verified, roles)`.
const USERS: [(&str, &str, bool, &[&str]); 3] = [
    ("admin", "admin.user@lunatech.nl", true, &["admin"]),
    ("normal", "normal.user@lunatech.nl", true, &[]),
    ("unverified", "unverified.user@lunatech.nl", false, &[]),
];

/// The access token lifetime, in seconds.
pub const LIFETIME: i64 = 300;

pub struct FakeKeycloak {
    pub issuer: String,
    pub client_id: String,
    /// `http://127.0.0.1:port/certs`
    pub jwks_url: String,
    clock: SharedClock,
    fetches: Arc<AtomicUsize>,
    server: JoinHandle<()>,
}

impl Drop for FakeKeycloak {
    fn drop(&mut self) {
        self.server.abort();
    }
}

fn jwks() -> Result<Value, String> {
    let all: Value = serde_json::from_str(PUBLIC_JWKS).map_err(|e| e.to_string())?;
    let mut key = all
        .get("rsa2048")
        .cloned()
        .ok_or("jwk-public.json has no rsa2048")?;
    key.as_object_mut()
        .ok_or("the rsa2048 entry of jwk-public.json is not an object")?
        .insert("kid".to_owned(), json!(KEY_ID));
    Ok(json!({"keys": [key]}))
}

impl FakeKeycloak {
    /// Starts the JWKS endpoint on `127.0.0.1:0`.
    pub async fn start(clock: SharedClock) -> Result<FakeKeycloak, String> {
        let body = jwks()?.to_string();
        let listener = TcpListener::bind(("127.0.0.1", 0))
            .await
            .map_err(|e| e.to_string())?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        let fetches = Arc::new(AtomicUsize::new(0));
        let counter = fetches.clone();
        let server = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                let (body, counter) = (body.clone(), counter.clone());
                tokio::spawn(async move {
                    let mut got = Vec::new();
                    let mut buf = [0u8; 2048];
                    while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                        match socket.read(&mut buf).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => got.extend_from_slice(&buf[..n]),
                        }
                    }
                    counter.fetch_add(1, Ordering::SeqCst);
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = socket.write_all(head.as_bytes()).await;
                    let _ = socket.write_all(body.as_bytes()).await;
                });
            }
        });
        Ok(FakeKeycloak {
            issuer: ISSUER.to_owned(),
            client_id: CLIENT_ID.to_owned(),
            jwks_url: format!("http://{addr}/certs"),
            clock,
            fetches,
            server,
        })
    }

    /// How many times the JWKS was fetched.
    pub fn fetches(&self) -> usize {
        self.fetches.load(Ordering::SeqCst)
    }

    /// The claims of the user behind `actor`, at the clock's instant; `None` for an unknown actor.
    pub fn claims(&self, actor: &str) -> Option<Value> {
        let (_, email, verified, roles) = USERS.iter().find(|u| u.0 == actor)?;
        let now = self.clock.now();
        Some(json!({
            "iss": self.issuer, "aud": self.client_id, "iat": now, "exp": now.saturating_add(LIFETIME),
            "email": email, "email_verified": verified, "roles": roles,
        }))
    }

    /// Signs any claims with the realm's key (a token of another issuer, an expired one).
    pub fn sign(&self, claims: &Value) -> Result<String, String> {
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some(KEY_ID.to_owned());
        encode(&header, claims, &EncodingKey::from_rsa_der(RSA_DER)).map_err(|e| e.to_string())
    }

    /// A token for a golden actor, minted now; `None` for an unknown actor.
    pub fn token(&self, actor: &str) -> Result<Option<String>, String> {
        self.claims(actor).map(|c| self.sign(&c)).transpose()
    }
}

impl Tokens for FakeKeycloak {
    fn token<'a>(&'a self, actor: &'a str) -> BoxFuture<'a, Result<Option<String>, String>> {
        Box::pin(async move { self.token(actor) })
    }
}

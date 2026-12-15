//! The edge of routing (U-00d1), where Ktor's routing differs from axum's: what happens to a
//! call before a route is chosen, and to every response after. Proven by `golden/DECODE`
//! 179-201.

use axum::extract::Request;
use axum::http::uri::PathAndQuery;
use axum::http::{Method, StatusCode, Uri, header};
use axum::middleware::Next;
use axum::response::Response;

use super::decode::ktor_decode_url_part;
use super::errors::text;

/// Before routing, inside CORS (`lib.rs`):
/// - a path whose `%` escapes do not decode is a 400 `Url decode failed for <target>`, on every
///   method (`SegmentedPath.kt:48`, `RoutingRoot.kt:84-87`; DECODE 179-182);
/// - empty path segments are skipped (`//offices` is `/offices`), a trailing slash is kept
///   (`SegmentedPath`; DECODE 196-202);
/// - HEAD matches no route: the legacy installs no `AutoHeadResponse` and its SPA does not enable
///   HEAD, so it gets 405 on an API path and 404 on an SPA path, query unread (DECODE 184-191).
///   axum's `get` would serve HEAD, so HEAD is routed under a method no route has.
pub async fn before_routing(mut req: Request, next: Next) -> Response {
    if ktor_decode_url_part(req.uri().path()).is_err() {
        let target = req.uri().path_and_query().map_or("", |p| p.as_str());
        return text(
            StatusCode::BAD_REQUEST,
            format!("Url decode failed for {target}"),
        );
    }
    if let Some(uri) = without_empty_segments(req.uri()) {
        *req.uri_mut() = uri;
    }
    if req.method() == Method::HEAD {
        // A valid token (RFC 9110 `tchar`s) that no route registers.
        if let Ok(m) = Method::from_bytes(b"LEGACY-HEAD") {
            *req.method_mut() = m;
        }
    }
    next.run(req).await
}

/// The URI with empty path segments removed, a trailing `/` kept; `None` when nothing changes.
fn without_empty_segments(uri: &Uri) -> Option<Uri> {
    let path = uri.path();
    if !path.contains("//") {
        return None;
    }
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let mut new_path = format!("/{}", segments.join("/"));
    if path.ends_with('/') && !segments.is_empty() {
        new_path.push('/');
    }
    let path_and_query = match uri.query() {
        Some(q) => format!("{new_path}?{q}"),
        None => new_path,
    };
    let mut parts = uri.clone().into_parts();
    parts.path_and_query = PathAndQuery::from_maybe_shared(path_and_query).ok();
    Uri::from_parts(parts).ok()
}

/// The legacy never sends `Allow` (DECODE 172-192); axum adds it to a 405 and to any response that
/// comes back through a method router's fallback (a CORS 403, for example). Outermost layer.
pub async fn strip_allow(req: Request, next: Next) -> Response {
    let mut res = next.run(req).await;
    res.headers_mut().remove(header::ALLOW);
    res
}

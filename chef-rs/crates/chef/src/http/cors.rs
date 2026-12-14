//! CORS as the legacy's Ktor plugin (`Application.kt:170-180`), checked against `golden/CORS`
//! (steps 122-129). `tower-http`'s CorsLayer never rejects, so this is reproduced by hand
//! (ADR-002 amendment 2):
//! - no `Origin`: untouched, no CORS headers (step 129);
//! - preflight (`OPTIONS` + `Origin` + `Access-Control-Request-Method`): 200 with the sorted allow
//!   lists and `max-age 86400` (122, 123), or 403 with no body and no CORS headers when the method
//!   or a requested header is not allowed (124, 125);
//! - other request with `Origin`: 403 when its method is not allowed (128), otherwise the route
//!   answers and gets `Access-Control-Allow-Origin: *` (126, 127).

use axum::body::Body;
use axum::extract::Request;
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

/// Ktor default methods (GET, POST, HEAD) plus the configured POST, OPTIONS, PUT, DELETE.
const ALLOWED_METHODS: [&str; 6] = ["DELETE", "GET", "HEAD", "OPTIONS", "POST", "PUT"];

/// The configured headers, as Ktor lists them in `Access-Control-Allow-Headers` (sorted).
const CONFIGURED_HEADERS: [&str; 4] = [
    "Access-Control-Allow-Headers",
    "Access-Control-Allow-Origin",
    "Authorization",
    "Content-Type",
];

/// Ktor also accepts the CORS-safelisted request headers without configuration.
const SIMPLE_HEADERS: [&str; 4] = [
    "accept",
    "accept-language",
    "content-language",
    "content-type",
];

const MAX_AGE: &str = "86400";

fn method_allowed(m: &str) -> bool {
    ALLOWED_METHODS.contains(&m)
}

fn header_allowed(h: &str) -> bool {
    let h = h.trim().to_ascii_lowercase();
    h.is_empty()
        || SIMPLE_HEADERS.contains(&h.as_str())
        || CONFIGURED_HEADERS
            .iter()
            .any(|c| c.eq_ignore_ascii_case(&h))
}

fn forbidden() -> Response {
    (StatusCode::FORBIDDEN, Body::empty()).into_response()
}

pub async fn cors(req: Request, next: Next) -> Response {
    let Some(_origin) = req.headers().get(header::ORIGIN) else {
        return next.run(req).await;
    };

    let requested_method = req
        .headers()
        .get(header::ACCESS_CONTROL_REQUEST_METHOD)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    if req.method() == Method::OPTIONS
        && let Some(method) = requested_method
    {
        let headers_ok = req
            .headers()
            .get_all(header::ACCESS_CONTROL_REQUEST_HEADERS)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .all(header_allowed);
        if !method_allowed(method.trim()) || !headers_ok {
            return forbidden();
        }
        let mut res = (StatusCode::OK, Body::empty()).into_response();
        let h = res.headers_mut();
        h.insert(
            header::ACCESS_CONTROL_ALLOW_ORIGIN,
            HeaderValue::from_static("*"),
        );
        h.insert(
            header::ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static("DELETE, GET, HEAD, OPTIONS, POST, PUT"),
        );
        h.insert(
            header::ACCESS_CONTROL_ALLOW_HEADERS,
            HeaderValue::from_static("Access-Control-Allow-Headers, Access-Control-Allow-Origin, Authorization, Content-Type"),
        );
        h.insert(
            header::ACCESS_CONTROL_MAX_AGE,
            HeaderValue::from_static(MAX_AGE),
        );
        return res;
    }

    if !method_allowed(req.method().as_str()) {
        return forbidden();
    }

    let mut res = next.run(req).await;
    res.headers_mut().insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_match_the_golden_preflight() {
        assert_eq!(
            ALLOWED_METHODS.join(", "),
            "DELETE, GET, HEAD, OPTIONS, POST, PUT"
        );
        assert_eq!(
            CONFIGURED_HEADERS.join(", "),
            "Access-Control-Allow-Headers, Access-Control-Allow-Origin, Authorization, Content-Type"
        );
    }

    #[test]
    fn header_rules() {
        assert!(header_allowed("authorization"));
        assert!(header_allowed(" Content-Type "));
        assert!(header_allowed("accept"));
        assert!(!header_allowed("x-custom"));
        assert!(!method_allowed("PATCH"));
    }
}

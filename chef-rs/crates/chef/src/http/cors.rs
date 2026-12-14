//! CORS as the legacy's Ktor plugin (`Application.kt:170-180`), checked against `golden/CORS`
//! (steps 122-129). `tower-http`'s CorsLayer never rejects, so this is reproduced by hand
//! (ADR-002 amendment 2):
//! - no `Origin`: untouched, no CORS headers (step 129);
//! - one valid `Origin` only (several or malformed: skipped, like no `Origin`); same origin skipped
//!   except for a preflight (Ktor `CORSUtils.kt`);
//! - preflight (any `OPTIONS` with `Origin`; needs an allowed `Access-Control-Request-Method`): 200 with the sorted allow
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

/// Ktor `isValidOrigin` (CORSUtils.kt:161-185): `null`, or `scheme://host[:digits][/]`.
fn is_valid_origin(origin: &str) -> bool {
    if origin.is_empty() {
        return false;
    }
    if origin == "null" {
        return true;
    }
    if origin.contains('%') {
        return false;
    }
    let Some(proto_end) = origin.find("://") else {
        return false;
    };
    if proto_end == 0 {
        return false;
    }
    let proto = &origin[..proto_end];
    let mut chars = proto.chars();
    let first_is_letter = chars.next().is_some_and(char::is_alphabetic);
    if !first_is_letter
        || !proto
            .chars()
            .all(|c| c.is_alphanumeric() || c == '-' || c == '+' || c == '.')
    {
        return false;
    }
    let Some(port_start) = port_digit_start(origin, proto_end + 3) else {
        return false;
    };
    let tail: Vec<char> = origin[port_start..].chars().collect();
    tail.iter()
        .enumerate()
        .all(|(i, c)| c.is_ascii_digit() || (i == tail.len() - 1 && *c == '/'))
}

/// Ktor `findPortDigitStartIndex`: index after `:`, or the end; `None` for `?` or a broken IPv6 literal.
fn port_digit_start(origin: &str, host_start: usize) -> Option<usize> {
    let bytes = origin.as_bytes();
    if host_start < bytes.len() && bytes[host_start] == b'[' {
        let end = origin[host_start..].find(']')? + host_start;
        return Some(
            origin[end..]
                .find(':')
                .map_or(origin.len(), |i| end + i + 1),
        );
    }
    for (i, b) in bytes.iter().enumerate().skip(host_start) {
        match b {
            b':' => return Some(i + 1),
            b'/' => return Some(origin.len()),
            b'?' => return None,
            _ => {}
        }
    }
    Some(origin.len())
}

/// Ktor `normalizeOrigin`: drop one trailing `/`, add the default port of http/https when none is given.
fn normalize_origin(origin: &str) -> String {
    if origin == "null" || origin == "*" {
        return origin.to_string();
    }
    let o = origin.strip_suffix('/').unwrap_or(origin);
    let host_start = o.find("://").map_or(0, |i| i + 3);
    let explicit_port = port_digit_start(o, host_start)
        .filter(|&i| i < o.len())
        .is_some_and(|i| o[i..].chars().all(|c| c.is_ascii_digit()));
    if explicit_port {
        return o.to_string();
    }
    match o.split(':').next() {
        Some("http") => format!("{o}:80"),
        Some("https") => format!("{o}:443"),
        _ => o.to_string(),
    }
}

/// Ktor `isSameOrigin` with the request's own `scheme://serverHost:serverPort`. The legacy sees
/// plain http (no XForwardedHeaders plugin), so the scheme is `http` and host/port come from `Host`.
fn is_same_origin(origin: &str, host_header: Option<&str>) -> bool {
    let Some(host) = host_header else {
        return false;
    };
    let with_port = if host
        .rsplit_once(':')
        .is_some_and(|(_, p)| p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty())
        && !host.ends_with(']')
    {
        host.to_string()
    } else {
        format!("{host}:80")
    };
    normalize_origin(&format!("http://{with_port}")) == normalize_origin(origin)
}

pub async fn cors(req: Request, next: Next) -> Response {
    // Exactly one Origin header, otherwise CORS is skipped (CORS.kt:93).
    let mut origins = req.headers().get_all(header::ORIGIN).iter();
    let origin = match (origins.next(), origins.next()) {
        (Some(o), None) => o.to_str().ok().map(str::to_string),
        _ => None,
    };
    let Some(origin) = origin else {
        return next.run(req).await;
    };
    // A malformed Origin skips CORS (CORS.kt:193).
    if !is_valid_origin(&origin) {
        return next.run(req).await;
    }
    let is_options = req.method() == Method::OPTIONS;
    let requested_method = req
        .headers()
        .get(header::ACCESS_CONTROL_REQUEST_METHOD)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    // Same origin: skipped, except for a real preflight (CORS.kt:198-205).
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok());
    if is_same_origin(&origin, host) && !(is_options && requested_method.is_some()) {
        return next.run(req).await;
    }

    // Every OPTIONS with an Origin goes to the preflight handler (CORS.kt:137); a missing or
    // unknown Access-Control-Request-Method is refused (CORSUtils.kt:119-121).
    if is_options {
        let method_ok = requested_method.as_deref().is_some_and(method_allowed);
        // A value that is not readable text cannot name an allowed header: refused, as Ktor
        // finds no match for it in its allowed set.
        let headers_ok = req
            .headers()
            .get_all(header::ACCESS_CONTROL_REQUEST_HEADERS)
            .iter()
            .all(|v| v.to_str().is_ok_and(|v| v.split(',').all(header_allowed)));
        if !method_ok || !headers_ok {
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
            HeaderValue::from_static(
                "Access-Control-Allow-Headers, Access-Control-Allow-Origin, Authorization, Content-Type",
            ),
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
        assert!(
            !method_allowed("put"),
            "Ktor HttpMethod values are case-sensitive"
        );
    }

    #[test]
    fn origin_validity_as_ktor() {
        for ok in [
            "null",
            "http://localhost:3000",
            "https://lunch.lunatech.nl",
            "http://h/",
            "http://[::1]:8080",
            "chrome-extension://abc",
        ] {
            assert!(is_valid_origin(ok), "{ok}");
        }
        for bad in [
            "",
            "localhost:3000",
            "://x",
            "1http://x",
            "http://x:3000x",
            "http://x?y",
            "http://%41",
            "http://[::1",
        ] {
            assert!(!is_valid_origin(bad), "{bad}");
        }
    }

    #[test]
    fn same_origin_as_ktor() {
        assert!(is_same_origin(
            "http://localhost:8080",
            Some("localhost:8080")
        ));
        assert!(is_same_origin(
            "http://lunch.lunatech.nl",
            Some("lunch.lunatech.nl")
        ));
        assert!(is_same_origin(
            "http://lunch.lunatech.nl/",
            Some("lunch.lunatech.nl:80")
        ));
        assert!(!is_same_origin(
            "https://lunch.lunatech.nl",
            Some("lunch.lunatech.nl")
        ));
        assert!(!is_same_origin(
            "http://localhost:3000",
            Some("localhost:8080")
        ));
        assert!(!is_same_origin("http://localhost:3000", None));
    }
}

//! Response shapes shared by every route.
//!
//! The legacy's StatusPages handles only `IllegalArgumentException` and `DateTimeParseException`
//! (`Application.kt:183-194`). Any other exception is rethrown and answered by the Ktor engine
//! with its status and the exception message as a plain-text body (D-1-11, platform part):
//! `unhandled` reproduces that shape for later units. The 401 and 403 helpers are in `http::auth`.

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

/// Ktor's text responses carry `text/plain; charset=UTF-8` (golden e.g. `A-03/expected/002`).
pub fn text(status: StatusCode, body: impl Into<String>) -> Response {
    let mut res = (status, body.into()).into_response();
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=UTF-8"),
    );
    res
}

/// An exception that no handler caught, as the engine answers it: status plus the message as text,
/// or the bare status when the exception has no message (Ktor `DefaultEnginePipeline.kt:109-111`).
pub fn unhandled(status: StatusCode, message: Option<&str>) -> Response {
    match message {
        Some(m) => text(status, m),
        None => empty(status),
    }
}

/// A status with no body and no content type (golden `A-01/expected/001`, `A-04/expected/019`).
pub fn empty(status: StatusCode) -> Response {
    status.into_response()
}

/// `call.respond(NotFound)`: no body, no content type (golden `A-04/expected/019`).
pub fn not_found() -> Response {
    empty(StatusCode::NOT_FOUND)
}

/// A JSON answer: `application/json` as the golden records it (no charset), the body as the
/// caller serialised it (whitespace is not compared, `parity.md`).
pub fn json(status: StatusCode, body: Vec<u8>) -> Response {
    let mut res = (status, body).into_response();
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    res
}

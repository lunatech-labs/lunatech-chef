//! `GET /health-check` (A-01): 200 with no body and no content type, no database check
//! (`routes/HealthCheck.kt:9`, golden `A-01/expected/001`).

use axum::http::StatusCode;
use axum::response::Response;

use super::errors::empty;

pub async fn health_check() -> Response {
    empty(StatusCode::OK)
}

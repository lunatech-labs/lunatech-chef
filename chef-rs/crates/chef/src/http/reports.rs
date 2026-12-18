//! `routes/Reports.kt`: `GET /reports?year=&month=`, behind `adminOnly` (`Application.kt:250-251`:
//! a normal user is a 403 before the parameters are read).
//!
//! The order inside the legacy's one `try`, kept: `year.toInt()` (a malformed value is the
//! exception's message), `month.toInt()`, **then** the missing-parameter 400 (so `year=x` with no
//! `month` is the parse error of `x`), then the window (the month is checked before the year), the
//! query, the workbook, base64. Any exception is a 400 with its message as text (D-1-11). The
//! workbook is answered **base64-encoded** under the xlsx content type (D-1-05).

use axum::Router;
use axum::extract::State;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use super::auth::AdminOnly;
use super::decode::{LegacyParams, Params, kotlin_to_int};
use super::errors::text;
use crate::AppState;
use crate::domain::report::{AttendeeReportEntry, build_workbook, month_window};
use crate::store;

/// `ContentType.Application.Xlsx`, no charset (golden A-18).
const XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// `call.parameters[name]?.toInt()`: `None` when the parameter is absent.
fn int_param(p: &Params, name: &str) -> Result<Option<i32>, String> {
    p.get(name)
        .map(|v| kotlin_to_int(v).map_err(|e| e.0))
        .transpose()
}

/// The whole body of the legacy's `try`: the 400 text of any exception, else the base64 text.
async fn build(state: &AppState, p: &Params) -> Result<String, String> {
    let year = int_param(p, "year")?;
    let month = int_param(p, "month")?;
    let (Some(year), Some(month)) = (year, month) else {
        return Err("Both year and month parameters are mandatory!".into());
    };
    let window = month_window(year, month).map_err(|e| e.0)?;
    let entries: Vec<AttendeeReportEntry> = match window {
        Some((first, last)) => {
            store::reports::get_list_attendees_by_month(&state.pool, first, last)
                .await
                .map_err(|e| {
                    tracing::error!("Error getting report: database error");
                    e.0
                })?
        }
        None => Vec::new(),
    };
    let bytes = state
        .workbook
        .write(&build_workbook(&entries))
        .map_err(|e| e.0)?;
    Ok(STANDARD.encode(bytes))
}

async fn report(
    State(state): State<AppState>,
    _: AdminOnly,
    LegacyParams(params): LegacyParams,
) -> Response {
    match build(&state, &params).await {
        Ok(encoded) => {
            let mut res = (StatusCode::OK, encoded).into_response();
            res.headers_mut()
                .insert(header::CONTENT_TYPE, HeaderValue::from_static(XLSX));
            res
        }
        Err(message) => text(StatusCode::BAD_REQUEST, message),
    }
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/reports", get(report))
}

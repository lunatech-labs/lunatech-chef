//! What each rule of the manifest covers, as code, so the manifest data can be checked against a
//! second statement of the same rule: the route rule that gives a step its owner (`backlog.md`,
//! "Splits", 2026-12-16) and the scope of each signed mask (`parity.md`).

use serde_json::Value;

use crate::scenario::Step;

/// A bad escape in a path: a `%` not followed by two hex digits.
fn bad_escape(path: &str) -> bool {
    let b = path.as_bytes();
    b.iter().enumerate().any(|(i, &c)| {
        c == b'%'
            && !(b.get(i + 1).is_some_and(u8::is_ascii_hexdigit)
                && b.get(i + 2).is_some_and(u8::is_ascii_hexdigit))
    })
}

/// The unit that owns a route's first path segment.
fn segment_owner(first: &str) -> Option<&'static str> {
    Some(match first {
        "health-check" => "U-00a",
        "offices" => "U-01",
        "dishes" | "menus" | "menusWithDishesInfo" => "U-02",
        "users" | "me" => "U-03",
        "schedules"
        | "schedulesWithMenusInfo"
        | "recurrentschedules"
        | "recurrentSchedulesWithMenusInfo" => "U-04",
        "schedulesWithAttendanceInfo"
        | "attendances"
        | "attendancesWithScheduleInfo"
        | "externalAttendances"
        | "externalAttendancesWithScheduleInfo" => "U-06",
        "reports" => "U-07",
        "slack" => "U-09",
        _ => return None,
    })
}

/// The route rule: the unit that owns the route the request resolves to. A request that reaches
/// no route belongs to U-00d1: a bad escape in the path, HEAD, a wrong method, and a non-GET on
/// an unknown path. A GET on the root, on an unknown path or on a path with a trailing slash is
/// the single-page app (U-00a). Empty path segments are skipped, as the legacy's routing does.
pub fn route_owner(method: &str, path: &str) -> &'static str {
    let path = path.split('?').next().unwrap_or("");
    if bad_escape(path) || method == "HEAD" {
        return "U-00d1";
    }
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let spa = if method == "GET" { "U-00a" } else { "U-00d1" };
    let (Some(first), false) = (segments.first(), path.ends_with('/')) else {
        return spa; // the root, or a trailing slash
    };
    match segment_owner(first) {
        None => spa,
        Some(owner) if matches!(method, "GET" | "POST" | "PUT" | "DELETE") => owner,
        Some(_) => "U-00d1", // PATCH, OPTIONS ...: 405
    }
}

/// The request path with labels replaced by a placeholder and empty segments removed.
fn plain_path(path: &str) -> String {
    let segments: Vec<&str> = path
        .split('?')
        .next()
        .unwrap_or("")
        .split('/')
        .filter(|s| !s.is_empty())
        .collect();
    format!("/{}", segments.join("/"))
}

const ERROR_TEXT: [&str; 5] = [
    "Failed to convert request body",
    "Cannot transform this request's content",
    "Illegal Content-Type header format",
    "Unable to decode query parameters",
    "Url decode failed for",
];
const JVM_PARSE_TEXT: [&str; 5] = [
    "Invalid UUID string",
    "Text '",
    "UUID string too large",
    "For input string",
    "Invalid value for MonthOfYear",
];
const ORDER_FREE: [&str; 3] = [
    "/offices",
    "/recurrentschedules",
    "/recurrentSchedulesWithMenusInfo",
];
const DATE_SET: [&str; 4] = [
    "/schedules",
    "/schedulesWithMenusInfo",
    "/schedulesWithAttendanceInfo",
    "/externalAttendancesWithScheduleInfo",
];

/// Whether the signed mask or accepted difference `kind` covers `step` (`parity.md`).
pub fn in_scope(kind: &str, step: &Step) -> bool {
    let Some(request) = &step.request else {
        return false;
    };
    let (status, body) = (step.expected.status, &step.expected.body);
    let path = plain_path(&request.path);
    let text = body.as_str().unwrap_or("");
    match kind {
        // an A-* route only: not the health check or the SPA (U-00a), not a request that reaches
        // no route (U-00d1); those are compared exactly
        "error-text" => {
            status == Some(400)
                && ERROR_TEXT.iter().any(|p| text.starts_with(p))
                && !matches!(
                    route_owner(&request.method, &request.path),
                    "U-00a" | "U-00d1"
                )
        }
        "jvm-parse-text" => {
            status == Some(400) && JVM_PARSE_TEXT.iter().any(|p| text.starts_with(p))
        }
        "post-offices-error-body" => {
            request.method == "POST"
                && path == "/offices"
                && status.is_some_and(|s| s >= 400)
                && body.is_object()
        }
        "order-free" => {
            request.method == "GET"
                && status == Some(200)
                && body.is_array()
                && ORDER_FREE.contains(&path.as_str())
        }
        "order-free-dishes" => {
            request.method == "GET" && status == Some(200) && !body.is_null() && is_menu_path(&path)
        }
        "date-order-set" => {
            request.method == "GET"
                && status == Some(200)
                && matches!(body, Value::Array(_))
                && (DATE_SET.contains(&path.as_str())
                    || path.starts_with("/attendancesWithScheduleInfo/"))
        }
        "accepted-difference" => step.interface == "DECODE" && matches!(step.n, 177 | 178),
        _ => false,
    }
}

/// `/menus`, `/menus/{id}`, `/menusWithDishesInfo`, `/menusWithDishesInfo/{id}`: bodies that
/// hold dish UUIDs whose order the legacy does not define.
fn is_menu_path(path: &str) -> bool {
    ["/menus", "/menusWithDishesInfo"]
        .iter()
        .any(|p| path == *p || path.starts_with(&format!("{p}/")))
}

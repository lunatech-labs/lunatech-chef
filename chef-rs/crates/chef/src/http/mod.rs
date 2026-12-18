//! HTTP layer: handlers and middleware. `routes()` below lists the production routes and `lib.rs`
//! (lead-owned) puts them in the application. This file, `store/mod.rs` and `domain/mod.rs` are
//! lead-owned: a unit adds its own lines only, one per line, in alphabetical order.

pub mod attendances;
pub mod attendances_with_schedule_info;
pub mod auth;
pub mod body;
pub mod cors;
pub mod decode;
pub mod dishes;
pub mod edge;
pub mod errors;
pub mod external_attendances;
pub mod external_attendances_with_schedule_info;
pub mod health;
pub mod json;
pub mod me;
pub mod menus;
pub mod menus_with_dishes_info;
pub mod offices;
pub mod readers;
pub mod recurrent_schedules;
pub mod recurrent_schedules_with_menus_info;
pub mod reports;
pub mod requests;
pub mod schedules;
pub mod schedules_with_attendance_info;
pub mod schedules_with_menus_info;
pub mod slack;
pub mod users;

use axum::Router;
use axum::extract::DefaultBodyLimit;

use crate::AppState;

/// The production routes of every unit built so far (`app` registers them; `app_with_routes`
/// takes only the extra routes of a test). A unit adds one `merge` line, in alphabetical order.
pub fn routes() -> Router<AppState> {
    Router::new()
        .merge(attendances::routes())
        .merge(attendances_with_schedule_info::routes())
        .merge(dishes::routes())
        .merge(external_attendances::routes())
        .merge(external_attendances_with_schedule_info::routes())
        .merge(me::routes())
        .merge(menus::routes())
        .merge(menus_with_dishes_info::routes())
        .merge(offices::routes())
        .merge(recurrent_schedules::routes())
        .merge(recurrent_schedules_with_menus_info::routes())
        .merge(reports::routes())
        .merge(schedules::routes())
        .merge(schedules_with_attendance_info::routes())
        .merge(schedules_with_menus_info::routes())
        .merge(slack::routes())
        .merge(users::routes())
        // Ktor reads a body of any size; axum's `Bytes` stops at 2 MiB with its own 413
        .layer(DefaultBodyLimit::disable())
}

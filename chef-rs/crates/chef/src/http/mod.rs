//! HTTP layer: handlers and middleware. The router itself is assembled in `lib.rs` (lead-owned).

pub mod auth;
pub mod cors;
pub mod decode;
pub mod edge;
pub mod errors;
pub mod health;

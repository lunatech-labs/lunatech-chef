//! HTTP layer: handlers and middleware. The router itself is assembled in `lib.rs` (lead-owned).

pub mod auth;
pub mod body;
pub mod cors;
pub mod decode;
pub mod edge;
pub mod errors;
pub mod health;
pub mod json;
pub mod readers;
pub mod requests;

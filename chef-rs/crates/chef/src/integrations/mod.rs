//! Outside systems (Keycloak JWKS in U-00c, Slack in U-09, SMTP in U-08, workbook bytes in U-07).
//! Implements `domain` traits; never imported by `http` or `jobs` directly.

pub mod keycloak;
pub mod mail;
pub mod slack;
pub mod workbook;

//! Parity harness (dev only). U-00b1a: the golden scenario, the labels, the manifest and the
//! rules it carries. U-00b1b: the raw client, the request builder, Slack signing, the
//! comparison and the report (in memory). U-00b1c: the replay loop and the schema fixture. U-00b2
//! adds the doubles.

pub mod client;
pub mod compare;
pub mod doubles;
pub mod labels;
pub mod manifest;
pub mod outcome;
pub mod replay;
pub mod request;
pub mod scenario;
pub mod schema;
pub mod scope;
pub mod slack;

use std::path::PathBuf;

/// `.modernisation/golden`, from this crate's place in the repository.
pub fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../.modernisation/golden")
}

/// `crates/parity/manifest.json`.
pub fn manifest_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("manifest.json")
}

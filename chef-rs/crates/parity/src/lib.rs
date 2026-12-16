//! Parity harness (dev only). U-00b1a: the golden scenario, the labels, the manifest and the
//! rules it carries (no server). U-00b1b adds the replay engine; U-00b2 the test doubles.

pub mod labels;
pub mod manifest;
pub mod scenario;
pub mod scope;

use std::path::PathBuf;

/// `.modernisation/golden`, from this crate's place in the repository.
pub fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../.modernisation/golden")
}

/// `crates/parity/manifest.json`.
pub fn manifest_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("manifest.json")
}

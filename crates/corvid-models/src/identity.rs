//! What names a model in a trace: its file, format and SHA-256, so a
//! prediction can be traced to the exact weights that made it, and a
//! changed file is never mistaken for the one a run recorded.

use crate::signature::ModelFormat;
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelIdentity {
    /// The path as the program names it.
    pub path: String,
    pub format: ModelFormat,
    /// The SHA-256 of the file's bytes, in lowercase hexadecimal.
    pub sha256: String,
}

/// The SHA-256 of `bytes` in lowercase hexadecimal, as `hash:sha256:`
/// pins are written.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

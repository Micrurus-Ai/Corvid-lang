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
    corvid_hex::encode(&Sha256::digest(bytes))
}

/// The provider name a local embedding model's identity is made under,
/// with its folder's SHA-256 as the model's id (embeddings E5).
pub const LOCAL_EMBEDDING_PROVIDER: &str = "local";

/// The identity of an embedding model: its provider and the provider's id
/// for it, hashed. Every stored vector carries it, the runtime checks it,
/// and the checker compares `Embedding<m>` types by it, so the one function
/// decides what "the same model" means everywhere.
pub fn embedding_model_identity(provider: &str, model_id: &str) -> String {
    sha256_hex(format!("{provider}:{model_id}").as_bytes())
}

/// The SHA-256 of the file at `path`, read a piece at a time, so a model
/// of several gigabytes is never held in memory to name it.
pub fn sha256_of_file(path: &std::path::Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(corvid_hex::encode(&hasher.finalize()))
}

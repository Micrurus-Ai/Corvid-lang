//! A Whisper model folder: `config.json`, `tokenizer.json` and
//! `model.safetensors`, the shape every published Whisper checkpoint has.
//! Its identity is the SHA-256 of a manifest naming each file with its own
//! SHA-256, so a change to any of the three is a changed model.

use crate::error::ModelError;
use sha2::{Digest, Sha256};
use std::path::Path;

/// The files a Whisper folder holds, in the order the manifest lists them.
pub const FILES: [&str; 3] = ["config.json", "model.safetensors", "tokenizer.json"];

/// The SHA-256 of the folder's manifest: one line per file, in name order,
/// `<name>  <sha256>\n`, the same lines `sha256sum` prints.
pub fn folder_sha256(folder: &Path, named: &str) -> Result<String, ModelError> {
    let mut manifest = String::new();
    for file in FILES {
        let path = folder.join(file);
        if !path.is_file() {
            return Err(ModelError::Invalid {
                path: named.to_string(),
                reason: format!(
                    "a Whisper model folder holds {}, and `{file}` is missing",
                    FILES.iter().map(|f| format!("`{f}`")).collect::<Vec<_>>().join(", ")
                ),
            });
        }
        let sha = crate::identity::sha256_of_file(&path)
            .map_err(|error| ModelError::Unreadable { path: format!("{named}/{file}"), reason: error.to_string() })?;
        manifest.push_str(&format!("{sha}  {file}\n"));
    }
    Ok(corvid_hex::encode(&Sha256::digest(manifest.as_bytes())))
}

#[cfg(feature = "whisper")]
/// The tensor names a safetensors file declares, from its header alone,
/// so a file that is not safetensors is refused without reading weights.
pub fn safetensors_names(path: &Path) -> Result<Vec<String>, String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut length = [0u8; 8];
    file.read_exact(&mut length).map_err(|_| "`model.safetensors` is too short to be safetensors".to_string())?;
    let length = u64::from_le_bytes(length);
    if length == 0 || length > 100_000_000 {
        return Err("`model.safetensors` does not start with a safetensors header".to_string());
    }
    let mut header = vec![0u8; length as usize];
    file.read_exact(&mut header).map_err(|_| "`model.safetensors` ends inside its header".to_string())?;
    let header: serde_json::Value =
        serde_json::from_slice(&header).map_err(|_| "`model.safetensors` has a header that is not JSON".to_string())?;
    let tensors = header.as_object().ok_or_else(|| "`model.safetensors` has a header that is not a table".to_string())?;
    Ok(tensors.keys().filter(|name| *name != "__metadata__").cloned().collect())
}

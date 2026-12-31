//! A fixed file's tag: the hex SHA-256 of its bytes. `corvid serve`
//! computes it when it starts, and `corvid build` when it embeds the file
//! in a built server, so both send the same `ETag`.

use sha2::{Digest, Sha256};

/// The tag of a file holding `bytes`.
pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

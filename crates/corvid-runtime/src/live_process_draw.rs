//! How the runtime names a [`LiveProcess`]: from `corvid_crypto`'s random
//! source. The lock code itself is handed its draw
//! ([`LiveProcess::open_with`]), since the server `corvid build` makes
//! runs it too, with a draw of its own.

use crate::live_process::LiveProcess;
use std::path::Path;

impl LiveProcess {
    /// A process whose lock is kept in `dir`, which other processes may
    /// share.
    pub fn open(dir: &Path) -> Result<Self, String> {
        Self::open_with(dir, draw)
    }

    /// A process whose work is kept in its own memory, which no other
    /// process can reach.
    pub fn alone() -> Result<Self, String> {
        Self::alone_with(draw)
    }
}

fn draw(bytes: &mut [u8; 16]) -> Result<(), String> {
    corvid_crypto::fill_random(bytes).map_err(|e| e.to_string())
}

//! Clap argument tree for `corvid keys *`: the data keys that seal a
//! database's `Secret` columns (encryption at rest).

use clap::Subcommand;

#[derive(Subcommand, Debug)]
pub enum KeysCommand {
    /// Print a new random data key, 32 bytes in base64, for a database's
    /// `encryption: key(secret("NAME"))`. Store it in that secret; it is
    /// printed once and never written anywhere by Corvid.
    New,
}

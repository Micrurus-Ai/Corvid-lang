//! Read a single signing seed or API key. Keep values out of diagnostics,
//! including errors from file and environment decoding.
use anyhow::{bail, Result};
use std::io::{IsTerminal, Read};
use std::path::PathBuf;

#[derive(clap::Args)]
pub(crate) struct KeyInput {
    /// Read the key from a file, or use - for piped standard input.
    #[arg(long, value_name = "PATH")]
    key_file: Option<PathBuf>,
    /// Read the key from the named environment variable.
    #[arg(long, value_name = "NAME")]
    key_env: Option<String>,
}

impl KeyInput {
    pub(crate) fn read(self, old_flag: &str, old_value: Option<String>) -> Result<String> {
        if old_value.is_some() {
            eprintln!("warning: {old_flag} exposes your key in shell history and the process list. Use --key-file PATH, --key-file - for a pipe, or --key-env NAME.");
        }
        let key = match (self.key_file, self.key_env, old_value) {
            (Some(path), None, None) => {
                let mut value = String::new();
                if path.as_os_str() == "-" {
                    let mut input = std::io::stdin().lock();
                    if input.is_terminal() {
                        bail!("Typing a key here would display it. Pipe it to --key-file - or use --key-file PATH.");
                    }
                    input.read_to_string(&mut value).map_err(|_| anyhow::anyhow!("Could not read the key. Pipe it as UTF-8 text to --key-file -."))?;
                } else {
                    value = std::fs::read_to_string(path).map_err(|_| anyhow::anyhow!("Could not read the key file. Check its path, permissions and UTF-8 encoding."))?;
                }
                if value.ends_with('\n') {
                    value.pop();
                    if value.ends_with('\r') {
                        value.pop();
                    }
                }
                value
            }
            (None, Some(name), None) => std::env::var(name).map_err(|_| anyhow::anyhow!("Could not read the key. Set the variable named by --key-env to UTF-8 text."))?,
            (None, None, Some(value)) => value,
            _ => bail!("Supply exactly one key. Use --key-file PATH, --key-file - for a pipe, or --key-env NAME."),
        };
        if key.is_empty() {
            bail!("The key is empty. Supply a nonempty key with --key-file or --key-env.");
        }
        Ok(key)
    }
}

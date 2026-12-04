//! Where the REPL keeps its line history: `%APPDATA%\corvid` on Windows,
//! `$XDG_DATA_HOME/corvid`, or `~/.local/share/corvid`.

use std::io;
use std::path::{Path, PathBuf};

const HISTORY_FILE: &str = "history";

pub(crate) fn history_path() -> io::Result<PathBuf> {
    let path = if cfg!(windows) {
        let appdata = std::env::var_os("APPDATA")
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA is not set"))?;
        history_path_from_vars(Some(PathBuf::from(appdata)), None, None)
    } else if let Some(data_home) = std::env::var_os("XDG_DATA_HOME") {
        history_path_from_vars(None, Some(PathBuf::from(data_home)), None)
    } else {
        let home = std::env::var_os("HOME")
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HOME is not set"))?;
        history_path_from_vars(None, None, Some(PathBuf::from(home)))
    };
    Ok(path)
}

pub(crate) fn history_path_from_vars(
    appdata: Option<PathBuf>,
    xdg_data_home: Option<PathBuf>,
    home: Option<PathBuf>,
) -> PathBuf {
    if let Some(appdata) = appdata {
        return appdata.join("corvid").join(HISTORY_FILE);
    }
    if let Some(data_home) = xdg_data_home {
        return data_home.join("corvid").join(HISTORY_FILE);
    }
    home.expect("home must be present")
        .join(".local")
        .join("share")
        .join("corvid")
        .join(HISTORY_FILE)
}

pub(crate) fn ensure_parent_dir(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    Ok(())
}

//! The folder server builds can share, so the Rust libraries a server
//! needs compile once and not once per project.
//!
//! `corvid build --target server` compiles a small Rust program with
//! cargo. Left alone, cargo compiles it inside the project
//! (`target/server/target`), so each new project compiles every library
//! again: about a minute before its own few seconds. When
//! `CORVID_SERVER_BUILD_CACHE` names a folder, cargo compiles there
//! instead, and every build that names the same folder reuses the
//! libraries the first one compiled. Each program's package carries a hash
//! of its folder (`server_package_name`), so two programs with one file
//! name keep their own executables in the shared folder, and Corvid still
//! copies the finished server into the project's `target/server/`.
//!
//! The variable is Corvid's own and not `CARGO_TARGET_DIR`, which cargo
//! honors too: that one also moves every other cargo build the same shell
//! runs, and a server build would then compile into another project's
//! build folder.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The variable that names the shared folder.
const SERVER_BUILD_CACHE: &str = "CORVID_SERVER_BUILD_CACHE";

/// What cargo is told so that it compiles in the shared folder: nothing
/// when the variable is not set, so cargo follows its own rules.
pub(super) fn cargo_arguments() -> anyhow::Result<Vec<OsString>> {
    let folder = shared_folder(std::env::var_os(SERVER_BUILD_CACHE), &std::env::current_dir()?)
        .map_err(anyhow::Error::msg)?;
    Ok(match folder {
        Some(folder) => vec!["--target-dir".into(), folder.into_os_string()],
        None => Vec::new(),
    })
}

/// The shared folder `named` asks for, made and checked for writing. An
/// empty value counts as not set; a relative one is taken from `current`,
/// where the command was run. A folder that cannot be written to is
/// refused here, by name, and not left for cargo to fail on halfway.
fn shared_folder(named: Option<OsString>, current: &Path) -> Result<Option<PathBuf>, String> {
    let Some(named) = named.filter(|value| !value.is_empty()) else {
        return Ok(None);
    };
    let folder = current.join(PathBuf::from(named));
    let refused = |err: std::io::Error| {
        format!(
            "`{SERVER_BUILD_CACHE}` names `{}`, which cannot be written to ({err}). Point it at a folder you can write to, or unset it to build inside the project.",
            folder.display()
        )
    };
    std::fs::create_dir_all(&folder).map_err(refused)?;
    let probe = folder.join(format!(".corvid-write-check-{}", std::process::id()));
    std::fs::write(&probe, b"").map_err(refused)?;
    let _ = std::fs::remove_file(&probe);
    Ok(Some(folder))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_shared_when_the_variable_is_not_set_or_empty() {
        let here = tempfile::tempdir().unwrap();
        assert_eq!(shared_folder(None, here.path()), Ok(None));
        assert_eq!(shared_folder(Some(OsString::new()), here.path()), Ok(None));
    }

    #[test]
    fn the_named_folder_is_made_and_a_relative_one_is_taken_from_where_the_command_ran() {
        let here = tempfile::tempdir().unwrap();
        let absolute = here.path().join("a").join("b");
        assert_eq!(shared_folder(Some(absolute.clone().into()), Path::new("/elsewhere")), Ok(Some(absolute.clone())));
        assert!(absolute.is_dir());
        let relative = shared_folder(Some("shared".into()), here.path()).unwrap().unwrap();
        assert_eq!(relative, here.path().join("shared"));
        assert!(relative.is_dir());
        assert_eq!(std::fs::read_dir(&relative).unwrap().count(), 0, "the write check leaves nothing behind");
    }

    #[test]
    fn a_folder_that_cannot_be_written_to_is_refused_by_name() {
        let here = tempfile::tempdir().unwrap();
        // A file stands where the folder should be.
        let taken = here.path().join("taken");
        std::fs::write(&taken, b"").unwrap();
        let said = shared_folder(Some(taken.clone().into()), here.path()).unwrap_err();
        assert!(said.contains("`CORVID_SERVER_BUILD_CACHE` names"), "{said}");
        assert!(said.contains(&taken.display().to_string()), "{said}");
        assert!(said.contains("unset it to build inside the project"), "{said}");
    }
}

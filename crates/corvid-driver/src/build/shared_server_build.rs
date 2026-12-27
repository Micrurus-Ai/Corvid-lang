//! The folder server builds can share, so the Rust libraries a server
//! needs compile once and not once per project.
//!
//! `corvid build --target server` compiles a small Rust program with
//! cargo. Left alone, cargo compiles it inside the project
//! (`target/server/target`), so each new project compiles every library
//! again: about a minute, before the seconds its own program takes. When
//! `CORVID_SERVER_BUILD_CACHE` names a folder, cargo compiles there
//! instead, and every build that names the same folder reuses the
//! libraries the first one compiled. Each program's package carries a hash
//! of its folder (`server_package_name`), so two programs with one file
//! name are compiled apart in the shared folder, and Corvid still
//! copies the finished server into the project's `target/server/`. Once it
//! is copied, what cargo compiled for the program itself is removed from
//! the shared folder, which then holds the libraries and nothing that grows
//! with each build.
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

/// Remove from the shared folder what cargo compiled for `package` itself,
/// once its server has been copied out. Each program's package is its
/// own, so left there they add up: a few megabytes for every project, and
/// for every test that builds one. The libraries stay. Nothing is removed
/// when no folder is shared: a project's own build folder is the
/// project's. A build is not failed for this: the server is made, and the
/// warning says what was left.
pub(super) fn remove_what_was_compiled_for(package: &str, manifest: &Path) {
    let Ok(shared) = cargo_arguments() else { return };
    let Some(folder) = shared.last() else { return };
    let removed = std::process::Command::new(super::server_build_cargo())
        .args(["clean", "--release", "--package", package, "--manifest-path"])
        .arg(manifest)
        .args(&shared)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !removed {
        eprintln!(
            "warning: the server is built, but what was compiled for it could not be removed from `{}` (`{SERVER_BUILD_CACHE}`), so that folder is a few megabytes larger.",
            Path::new(folder).display()
        );
    }
}

/// The shared folder `named` asks for, checked for writing. An empty value
/// counts as not set; a relative one is taken from `current`, where the
/// command was run.
///
/// Cargo makes the folder itself, and marks a folder it made as a build
/// folder (`CACHEDIR.TAG`); it removes files only from a folder so marked.
/// So a folder that is missing or empty is left for cargo to make, and one
/// that holds other files is refused: nothing a person keeps there is
/// compiled over or removed. A folder that cannot be written to is refused
/// here too, by name, and not left for cargo to fail on halfway.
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
    if folder.exists() && !folder.is_dir() {
        return Err(refused(std::io::Error::other("a file is in its place")));
    }
    // Looked at in this order, so a folder cargo makes meanwhile for
    // another build, marked from the moment it exists, is never taken
    // for someone's own.
    let exists = folder.is_dir();
    let marked = folder.join("CACHEDIR.TAG").is_file();
    if exists && !marked {
        // Empty: cargo makes it again, marked. `remove_dir` removes only
        // an empty folder, so this is also the check that it is empty.
        std::fs::remove_dir(&folder).map_err(|_| {
            format!(
                "`{SERVER_BUILD_CACHE}` names `{}`, which holds files that are not a server build's. Name a new or empty folder, so that nothing of yours is compiled over or removed, or unset it to build inside the project.",
                folder.display()
            )
        })?;
    }
    let written = if marked {
        folder.clone()
    } else {
        let parent = folder.parent().unwrap_or(current).to_path_buf();
        std::fs::create_dir_all(&parent).map_err(refused)?;
        parent
    };
    let probe = written.join(format!(".corvid-write-check-{}", std::process::id()));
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
    fn a_new_folder_is_left_for_cargo_to_make_and_a_relative_one_is_taken_from_where_the_command_ran() {
        let here = tempfile::tempdir().unwrap();
        let absolute = here.path().join("a").join("b");
        assert_eq!(shared_folder(Some(absolute.clone().into()), Path::new("/elsewhere")), Ok(Some(absolute.clone())));
        assert!(absolute.parent().unwrap().is_dir(), "the folder it goes in is made");
        assert!(!absolute.exists(), "cargo makes the folder, and marks it as a build folder");
        assert_eq!(shared_folder(Some("shared".into()), here.path()), Ok(Some(here.path().join("shared"))));
        assert_eq!(std::fs::read_dir(here.path()).unwrap().count(), 1, "the write check leaves nothing behind");
    }

    #[test]
    fn an_empty_folder_is_handed_to_cargo_and_a_build_folder_is_used_as_it_is() {
        let here = tempfile::tempdir().unwrap();
        let empty = here.path().join("empty");
        std::fs::create_dir(&empty).unwrap();
        assert_eq!(shared_folder(Some(empty.clone().into()), here.path()), Ok(Some(empty.clone())));
        assert!(!empty.exists(), "an empty folder is removed, for cargo to make and mark");

        let built = here.path().join("built");
        std::fs::create_dir(&built).unwrap();
        std::fs::write(built.join("CACHEDIR.TAG"), b"Signature: 8a477f597d28d172789f06886806bc55").unwrap();
        std::fs::write(built.join("kept"), b"a library").unwrap();
        assert_eq!(shared_folder(Some(built.clone().into()), here.path()), Ok(Some(built.clone())));
        assert_eq!(std::fs::read_dir(&built).unwrap().count(), 2, "what a build left is kept, and the write check leaves nothing");
    }

    #[test]
    fn a_folder_holding_other_files_is_refused_and_keeps_them() {
        let here = tempfile::tempdir().unwrap();
        let theirs = here.path().join("documents");
        std::fs::create_dir(&theirs).unwrap();
        std::fs::write(theirs.join("letter.txt"), b"kept").unwrap();
        let said = shared_folder(Some(theirs.clone().into()), here.path()).unwrap_err();
        assert!(said.contains("holds files that are not a server build's"), "{said}");
        assert!(said.contains(&theirs.display().to_string()), "{said}");
        assert_eq!(std::fs::read(theirs.join("letter.txt")).unwrap(), b"kept");
    }

    #[test]
    fn a_folder_that_cannot_be_written_to_is_refused_by_name() {
        let here = tempfile::tempdir().unwrap();
        // A file stands where the folder's parent should be.
        let taken = here.path().join("taken");
        std::fs::write(&taken, b"").unwrap();
        let named = taken.join("builds");
        let said = shared_folder(Some(named.clone().into()), here.path()).unwrap_err();
        assert!(said.contains("`CORVID_SERVER_BUILD_CACHE` names"), "{said}");
        assert!(said.contains(&named.display().to_string()), "{said}");
        assert!(said.contains("unset it to build inside the project"), "{said}");
        let said = shared_folder(Some(taken.clone().into()), here.path()).unwrap_err();
        assert!(said.contains("a file is in its place"), "{said}");
    }
}

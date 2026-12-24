//! Locating the `corvid-native-runtime` staticlib a native build links, and
//! checking that it holds the runtime this compiler was built against.
//!
//! Every archive holding the runtime exports
//! `corvid_native_runtime::runtime_stamp::RUNTIME_STAMP_SYMBOL`, named after a
//! stamp of the runtime's sources. Before a link, the archive's symbol
//! index is searched for this compiler's stamp. A stale archive in the
//! development target directory is rebuilt; any other stale archive is
//! refused, never linked, because a runtime built from other sources
//! can lack an export the generated code calls or disagree with it.
//! Binary and library links both resolve the archive here.

use crate::errors::CodegenError;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::SystemTime;

/// The runtime archive to link, checked against this compiler's stamp.
pub(crate) fn runtime_staticlib_path(compiler: &cc::Tool) -> Result<PathBuf, CodegenError> {
    // Tests can route through `CORVID_RUNTIME_STATICLIB_OVERRIDE` to
    // pick a Rust staticlib that already bundles `corvid-runtime`
    // transitively (e.g. `corvid_test_tools.lib`). Linking the
    // override on its own avoids the duplicate-`std` LNK2005 that
    // pairing it with the standalone `corvid_runtime.lib` would
    // produce on MSVC. Outside tests this stays unset and the
    // default lib is built and used.
    if let Some(override_path) = std::env::var_os("CORVID_RUNTIME_STATICLIB_OVERRIDE") {
        let path = PathBuf::from(override_path);
        if !path.exists() {
            return Err(CodegenError::link(format!(
                "CORVID_RUNTIME_STATICLIB_OVERRIDE points at non-existent path `{}`",
                path.display()
            )));
        }
        if !holds_this_runtime(&path)? {
            return Err(CodegenError::link(stale_override_diagnostic(&path)));
        }
        return Ok(path);
    }
    let runtime_lib_name = if compiler.is_like_msvc() {
        "corvid_native_runtime.lib"
    } else {
        "libcorvid_native_runtime.a"
    };
    let dev_dir = crate::staticlib_discovery::guess_dev_target_profile_dir();
    // Fast path: the staticlib is already on disk in a location we
    // can discover, and holds this compiler's runtime.
    if let Some(location) = crate::staticlib_discovery::discover_staticlib(runtime_lib_name) {
        let in_dev_dir = dev_dir.as_deref().is_some_and(|dir| location.path.parent() == Some(dir));
        if holds_this_runtime(&location.path)? {
            // Only the development archive is rewritten by builds; an
            // installed one never changes, and may sit where no copy can go.
            return if in_dev_dir { settled_copy(&location.path) } else { Ok(location.path) };
        }
        if !in_dev_dir {
            return Err(CodegenError::link(stale_archive_diagnostic(&location.path, location.strategy.description())));
        }
    }
    // Slow path: no staticlib on disk, or a stale one in the
    // development target directory. Build it into the canonical Cargo
    // `target/<profile>/` layout discovered from `current_exe()`.
    let staticlib_dir = dev_dir.ok_or_else(|| {
        CodegenError::link(crate::link::missing_staticlib_diagnostic(Path::new(runtime_lib_name)))
    })?;
    let runtime_staticlib_path = staticlib_dir.join(runtime_lib_name);
    // One rebuild at a time in this process: two threads that both found
    // the archive stale would otherwise each start one.
    let _one_rebuild = REBUILD.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    // Another process may rebuild the same archive at the same moment, and
    // Cargo writes it in place, so a check can read it half written. A
    // check that fails is rebuilt and read again, a few times, before the
    // archive is called stale.
    let mut holds = false;
    for _ in 0..REBUILD_ATTEMPTS {
        build_runtime_staticlib(&staticlib_dir, &runtime_staticlib_path)?;
        if !runtime_staticlib_path.exists() {
            return Err(CodegenError::link(format!(
                "corvid-native-runtime staticlib missing at `{}` after auto-build.",
                runtime_staticlib_path.display()
            )));
        }
        forget_checked(&runtime_staticlib_path);
        if holds_this_runtime(&runtime_staticlib_path)? {
            holds = true;
            break;
        }
    }
    if !holds {
        return Err(CodegenError::link(format!(
            "the corvid-native-runtime staticlib rebuilt at `{}` still holds a different runtime than this compiler was built with, so the compiler is older than this checkout's runtime sources. Rebuild the compiler too (`cargo build -p corvid-cli`).",
            runtime_staticlib_path.display()
        )));
    }
    settled_copy(&runtime_staticlib_path)
}

/// Rebuilds of the development archive in this process, one at a time.
static REBUILD: Mutex<()> = Mutex::new(());

/// How many times a rebuilt archive is read before it is called stale.
const REBUILD_ATTEMPTS: usize = 3;

/// A copy of the checked archive at `path` that never changes, named for
/// this compiler's runtime, beside it: the file a link reads. Cargo rewrites
/// the archive in place when any process rebuilds it, so a link reading that
/// file while another build writes it could read half an archive. The copy is
/// written to a temporary name and renamed into place, so it is whole the
/// moment it exists, and it is checked again before it is used.
fn settled_copy(path: &Path) -> Result<PathBuf, CodegenError> {
    let Some(dir) = path.parent() else { return Ok(path.to_path_buf()) };
    let name = path.file_name().and_then(|name| name.to_str()).unwrap_or("corvid_native_runtime");
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, "a"));
    let stamp = corvid_native_runtime::runtime_stamp::RUNTIME_STAMP_SYMBOL.trim_start_matches("corvid_runtime_stamp_");
    let settled = dir.join(format!("{stem}-{stamp}.{extension}"));
    if settled.exists() && holds_this_runtime(&settled)? {
        return Ok(settled);
    }
    let staging = tempfile::Builder::new()
        .prefix(&format!(".{stem}-"))
        .tempfile_in(dir)
        .map_err(|err| CodegenError::link(format!("stage a copy of `{}`: {err}", path.display())))?;
    std::fs::copy(path, staging.path()).map_err(|err| CodegenError::link(format!("copy `{}`: {err}", path.display())))?;
    let persisted = staging.persist(&settled).map(|_| ()).map_err(|err| err.error);
    if settled_by_another(persisted, &settled, holds_this_runtime)
        .map_err(|err| CodegenError::link(format!("settle the copy of `{}`: {err}", path.display())))?
    {
        return Ok(settled);
    }
    forget_checked(&settled);
    // Copies for other runtimes are stale now. A link still reading one keeps
    // it open, so a removal that fails is left for the next build.
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let other = entry.path();
            let file = other.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
            if other != settled && file.starts_with(&format!("{stem}-")) && file.ends_with(&format!(".{extension}")) {
                let _ = std::fs::remove_file(&other);
            }
        }
    }
    if !holds_this_runtime(&settled)? {
        // The archive changed while it was copied: link it as found, after
        // its own check, rather than a copy of half of it.
        let _ = std::fs::remove_file(&settled);
        return Ok(path.to_path_buf());
    }
    Ok(settled)
}

/// Whether the copy at `settled` was settled by another build at the same
/// moment, so it is used as it is: `Ok(false)` when this build's rename
/// worked. Two builds of one runtime settle the same name, and Windows
/// refuses a rename onto a file another process has open. When the rename
/// fails and a whole copy that checks out is already there, it is the same
/// archive, so the failure is no failure. Any other failure is returned.
fn settled_by_another(
    persisted: std::io::Result<()>,
    settled: &Path,
    holds: impl Fn(&Path) -> Result<bool, CodegenError>,
) -> Result<bool, std::io::Error> {
    let Err(error) = persisted else { return Ok(false) };
    if settled.exists() {
        forget_checked(settled);
        if holds(settled).unwrap_or(false) {
            return Ok(true);
        }
    }
    Err(error)
}

/// Drop what is remembered about the archive at `path`, so the next check
/// reads it again.
fn forget_checked(path: &Path) {
    let mut checked = CHECKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(checked) = checked.as_mut() {
        checked.remove(path);
    }
}

fn stale_override_diagnostic(path: &Path) -> String {
    format!(
        "`{}` (CORVID_RUNTIME_STATICLIB_OVERRIDE) holds a different corvid-runtime than this compiler was built with, so linking it could miss or misuse a runtime export. Rebuild the library that bundles the runtime (for the test tools, `cargo build -p corvid-test-tools --release`).",
        path.display()
    )
}

fn stale_archive_diagnostic(path: &Path, found_by: &str) -> String {
    format!(
        "the corvid-native-runtime staticlib at `{}` (found through {found_by}) holds a different runtime than this compiler was built with, so linking it could miss or misuse a runtime export. Install the staticlib that ships with this compiler, or rebuild it from the same sources (`cargo build -p corvid-native-runtime`, with the model engines the compiler was built with).",
        path.display()
    )
}

/// Archives already checked in this process, by path, size and change
/// time, so a test that links many binaries reads each index once.
static CHECKED: Mutex<Option<HashMap<PathBuf, (u64, Option<SystemTime>, bool)>>> = Mutex::new(None);

/// Whether the archive at `path` holds the runtime this compiler was
/// built against.
fn holds_this_runtime(path: &Path) -> Result<bool, CodegenError> {
    let metadata = std::fs::metadata(path)
        .map_err(|err| CodegenError::link(format!("read `{}`: {err}", path.display())))?;
    let identity = (metadata.len(), metadata.modified().ok());
    let mut checked = CHECKED.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let checked = checked.get_or_insert_with(HashMap::new);
    if let Some(&(len, modified, holds)) = checked.get(path) {
        if (len, modified) == identity {
            return Ok(holds);
        }
    }
    let holds = archive_holds_symbol(path, corvid_native_runtime::runtime_stamp::RUNTIME_STAMP_SYMBOL)
        .map_err(|err| CodegenError::link(format!("read the symbol index of `{}`: {err}", path.display())))?;
    checked.insert(path.to_path_buf(), (identity.0, identity.1, holds));
    Ok(holds)
}

/// Whether an `ar` archive (Unix `.a` or MSVC `.lib`) names `symbol`.
/// Reads only the archive's first member when it is the symbol index
/// (`/`, `/SYM64/` or `__.SYMDEF`), which lists every symbol the
/// archive defines; otherwise searches the whole archive.
pub(crate) fn archive_holds_symbol(path: &Path, symbol: &str) -> std::io::Result<bool> {
    let mut file = std::fs::File::open(path)?;
    let mut magic = [0u8; 8];
    if file.read_exact(&mut magic).is_err() || &magic != b"!<arch>\n" {
        return Ok(false);
    }
    let mut header = [0u8; 60];
    file.read_exact(&mut header)?;
    let name = String::from_utf8_lossy(&header[..16]).trim_end().to_string();
    let size: u64 = String::from_utf8_lossy(&header[48..58]).trim().parse().unwrap_or(0);
    let mut member = Vec::new();
    (&mut file).take(size).read_to_end(&mut member)?;
    let is_index = name == "/" || name == "/SYM64/" || name.starts_with("__.SYMDEF") || (name.starts_with("#1/") && member.starts_with(b"__.SYMDEF"));
    if !is_index {
        file.read_to_end(&mut member)?;
    }
    let needle = symbol.as_bytes();
    Ok(member.windows(needle.len()).any(|window| window == needle))
}

#[cfg(test)]
mod tests {
    use super::{archive_holds_symbol, settled_by_another};
    use std::io::{Error, ErrorKind};

    fn refused() -> std::io::Result<()> {
        Err(Error::new(ErrorKind::PermissionDenied, "Access is denied. (os error 5)"))
    }

    /// Two builds settle the same copy at once; Windows refuses the second
    /// rename. The copy the first one settled is used.
    #[test]
    fn a_copy_another_build_settled_first_is_used() {
        let dir = tempfile::tempdir().unwrap();
        let settled = dir.path().join("corvid_native_runtime-stamp.lib");
        std::fs::write(&settled, b"whole").unwrap();
        assert!(settled_by_another(refused(), &settled, |_| Ok(true)).unwrap());
        assert!(!settled_by_another(Ok(()), &settled, |_| Ok(true)).unwrap(), "a rename that worked is this build's own");
    }

    /// No copy there, or one that does not check out: the rename's failure
    /// stands.
    #[test]
    fn a_failed_rename_with_no_good_copy_fails() {
        let dir = tempfile::tempdir().unwrap();
        let settled = dir.path().join("corvid_native_runtime-stamp.lib");
        let missing = settled_by_another(refused(), &settled, |_| Ok(true)).unwrap_err();
        assert_eq!(missing.kind(), ErrorKind::PermissionDenied);
        std::fs::write(&settled, b"half").unwrap();
        assert!(settled_by_another(refused(), &settled, |_| Ok(false)).is_err(), "a copy of another runtime is not used");
    }

    fn archive(members: &[(&str, &[u8])]) -> Vec<u8> {
        let mut bytes = b"!<arch>\n".to_vec();
        for (name, data) in members {
            bytes.extend(format!("{name:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n", 0, 0, 0, 644, data.len()).as_bytes());
            bytes.extend(*data);
            if data.len() % 2 == 1 {
                bytes.push(b'\n');
            }
        }
        bytes
    }

    fn holds(bytes: &[u8], symbol: &str) -> bool {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lib.a");
        std::fs::write(&path, bytes).unwrap();
        archive_holds_symbol(&path, symbol).unwrap()
    }

    #[test]
    fn the_symbol_index_decides() {
        let current = archive(&[("/", b"\0\0\0\x01corvid_runtime_stamp_new\0"), ("alloc.o/", b"code")]);
        assert!(holds(&current, "corvid_runtime_stamp_new"));
        assert!(!holds(&current, "corvid_runtime_stamp_old"));
    }

    #[test]
    fn an_archive_without_an_index_is_searched_whole() {
        let unindexed = archive(&[("alloc.o/", b"code"), ("stamp.o/", b"corvid_runtime_stamp_new")]);
        assert!(holds(&unindexed, "corvid_runtime_stamp_new"));
    }

    /// A link reads a whole copy named for its runtime, never the archive a
    /// build may be rewriting, and copies for older runtimes are removed.
    #[test]
    fn a_checked_archive_is_linked_from_a_settled_copy() {
        let dir = tempfile::tempdir().unwrap();
        let symbol = corvid_native_runtime::runtime_stamp::RUNTIME_STAMP_SYMBOL;
        let index = format!("   {symbol} ");
        let path = dir.path().join("libcorvid_native_runtime.a");
        std::fs::write(&path, archive(&[("/", index.as_bytes()), ("stamp.o/", b"code")])).unwrap();
        let older = dir.path().join("libcorvid_native_runtime-0000.a");
        std::fs::write(&older, b"an older runtime").unwrap();

        let settled = crate::runtime_staticlib::settled_copy(&path).unwrap();
        let stamp = symbol.trim_start_matches("corvid_runtime_stamp_");
        assert_eq!(settled, dir.path().join(format!("libcorvid_native_runtime-{stamp}.a")));
        assert_eq!(std::fs::read(&settled).unwrap(), std::fs::read(&path).unwrap());
        assert!(!older.exists(), "a copy for another runtime is removed");
        assert_eq!(crate::runtime_staticlib::settled_copy(&path).unwrap(), settled, "the copy is reused");
    }

    #[test]
    fn a_file_that_is_not_an_archive_holds_nothing() {
        assert!(!holds(b"not an archive", "corvid_runtime_stamp_new"));
    }
}

/// The `corvid-native-runtime` features the archive is rebuilt with: the
/// ones the crate this compiler links was compiled with, so the rebuilt
/// archive carries the stamp this compiler checks for.
pub(crate) fn archive_features() -> &'static [&'static str] {
    corvid_native_runtime::ENGINE_FEATURES
}

fn build_runtime_staticlib(
    staticlib_dir: &Path,
    runtime_staticlib_path: &Path,
) -> Result<(), CodegenError> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir
        .ancestors()
        .nth(2)
        .ok_or_else(|| CodegenError::link("locate workspace root for the corvid-native-runtime build"))?;
    let profile = staticlib_dir
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let mut cmd = Command::new("cargo");
    cmd.arg("build").arg("-p").arg("corvid-native-runtime");
    if profile.eq_ignore_ascii_case("release") {
        cmd.arg("--release");
    }
    // The archive holds the model engines this compiler holds, so a native
    // binary runs the models the interpreter runs; the archive's stamp
    // covers them.
    let engines = archive_features();
    if !engines.is_empty() {
        cmd.arg("--features").arg(engines.join(","));
    }
    let output = cmd.current_dir(workspace_root).output().map_err(|err| {
        CodegenError::link(format!("spawn `cargo build -p corvid-native-runtime`: {err}"))
    })?;
    if !output.status.success() {
        return Err(CodegenError::link(format!(
            "auto-build of the corvid-native-runtime staticlib for `{}` failed: {}{}",
            runtime_staticlib_path.display(),
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout),
        )));
    }
    Ok(())
}

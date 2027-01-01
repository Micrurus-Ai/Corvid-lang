//! What a built program, library or runner was made for, from the mark
//! its build put in it, and the one decision of which test switches it
//! honours.
//!
//! A build for tests emits one call, `corvid_built_for_tests(quiet)`,
//! where what it makes starts and before its runtime is built. A plain
//! build emits none, so a plain program honours no test switch: started
//! with one set, it refuses to start and names it
//! (`crate::test_switches`). The mark comes from the code, so neither the
//! environment nor a file beside the binary can give a plain build one.

#![deny(clippy::undocumented_unsafe_blocks)]

use crate::test_switches::{self, Honoured, MadeFor};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

/// Set by the mark: the build was made for tests.
static FOR_TESTS: AtomicBool = AtomicBool::new(false);
/// Set by the mark of a runner whose parent says which switches are on:
/// it keeps that line to itself.
static QUIET: AtomicBool = AtomicBool::new(false);

/// The mark a build for tests emits where what it makes starts. `quiet`
/// is nonzero in a runner, whose parent says the line.
#[no_mangle]
pub extern "C" fn corvid_built_for_tests(quiet: i64) {
    QUIET.store(quiet != 0, Ordering::Release);
    FOR_TESTS.store(true, Ordering::Release);
}

/// Whether what is running was built for tests.
pub fn built_for_tests() -> bool {
    FOR_TESTS.load(Ordering::Acquire)
}

/// The switches this built program honours, decided from its mark and its
/// environment, with the line said as it starts; or its refusal to start,
/// as the line it prints before it stops.
pub(super) fn honoured() -> Result<Honoured, String> {
    let honoured = test_switches::decide(&MadeFor::built_program(built_for_tests())).map_err(|refusal| format!("corvid: {refusal}"))?;
    if !QUIET.load(Ordering::Acquire) {
        honoured.say_line_once();
    }
    Ok(honoured)
}

/// The SHA-256 of the `corvid.toml` the build put beside the program,
/// empty when it put none. Unset when nothing is checked: a library, a
/// binary `corvid run` builds and runs at once, a build from before this
/// mark.
static BUILT_WITH_SETTINGS: OnceLock<String> = OnceLock::new();

/// The mark of the settings a build put beside what it makes, where it
/// starts and before its runtime is built.
///
/// # Safety
/// `sha256` must be a live Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_built_with_settings(sha256: crate::abi::CorvidString) {
    // SAFETY: the caller promises `sha256` is a live Corvid string.
    let _ = BUILT_WITH_SETTINGS.set(unsafe { sha256.as_str() }.to_string());
}

/// Whether the `corvid.toml` beside the program is the one it was built
/// with, or its refusal to start, as the line it prints before it stops.
///
/// Every build of a project into one folder puts its `corvid.toml` there,
/// so a program built earlier would otherwise count its model calls, and
/// so its `@budget`, with prices a later build left. A file an operator
/// names with `CORVID_CONFIG` is their choice at the deployment, and is
/// taken as it is.
pub(super) fn settings_refusal() -> Result<(), String> {
    let Some(recorded) = BUILT_WITH_SETTINGS.get() else { return Ok(()) };
    if crate::llm::answer_source::named_config().is_some() {
        return Ok(());
    }
    let Some(beside) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join("corvid.toml"))) else { return Ok(()) };
    settings_refusal_of(recorded, &beside)
}

/// [`settings_refusal`] for the file at `beside`, held to `recorded`.
fn settings_refusal_of(recorded: &str, beside: &Path) -> Result<(), String> {
    const CHOICES: &str = "build it again, or name the settings file it should use with `CORVID_CONFIG`";
    let shown = beside.display();
    match (recorded.is_empty(), std::fs::read(beside)) {
        (true, Err(_)) => Ok(()),
        (true, Ok(_)) => Err(format!(
            "corvid: this program was built with no `corvid.toml`, and one is beside it now, at `{shown}`, which another build put there; {CHOICES}"
        )),
        (false, Err(error)) if error.kind() == std::io::ErrorKind::NotFound => Err(format!(
            "corvid: the `corvid.toml` this program was built with is missing: it is not at `{shown}`, where the build put it; put it back, {CHOICES}"
        )),
        (false, Err(error)) => Err(format!("corvid: the `corvid.toml` this program was built with cannot be read at `{shown}` ({error}); {CHOICES}")),
        (false, Ok(contents)) if crate::python_calls::sha256_hex(&contents) == recorded => Ok(()),
        (false, Ok(_)) => Err(format!(
            "corvid: `{shown}` is not the `corvid.toml` this program was built with: it changed after the build, perhaps because another build of this project put its own there, and its prices would count this program's budget; {CHOICES}"
        )),
    }
}

#[cfg(test)]
mod settings_tests {
    use super::settings_refusal_of;

    fn sha(text: &str) -> String {
        crate::python_calls::sha256_hex(text.as_bytes())
    }

    #[test]
    fn the_file_the_program_was_built_with_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let beside = dir.path().join("corvid.toml");
        std::fs::write(&beside, "[llm]\n").unwrap();
        assert_eq!(settings_refusal_of(&sha("[llm]\n"), &beside), Ok(()));
    }

    #[test]
    fn a_changed_file_is_refused_as_changed() {
        let dir = tempfile::tempdir().unwrap();
        let beside = dir.path().join("corvid.toml");
        std::fs::write(&beside, "[llm]\n# cheaper\n").unwrap();
        let refused = settings_refusal_of(&sha("[llm]\n"), &beside).unwrap_err();
        assert!(refused.contains("is not the `corvid.toml` this program was built with"), "{refused}");
        assert!(refused.contains("`CORVID_CONFIG`"), "{refused}");
    }

    #[test]
    fn a_missing_file_is_called_missing() {
        let dir = tempfile::tempdir().unwrap();
        let refused = settings_refusal_of(&sha("[llm]\n"), &dir.path().join("corvid.toml")).unwrap_err();
        assert!(refused.contains("is missing"), "{refused}");
        assert!(!refused.contains("changed"), "{refused}");
    }

    #[test]
    fn a_file_where_the_build_put_none_is_refused_and_none_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let beside = dir.path().join("corvid.toml");
        assert_eq!(settings_refusal_of("", &beside), Ok(()));
        std::fs::write(&beside, "[llm]\n").unwrap();
        let refused = settings_refusal_of("", &beside).unwrap_err();
        assert!(refused.contains("was built with no `corvid.toml`"), "{refused}");
    }
}

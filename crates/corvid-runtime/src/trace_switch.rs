//! What the person running a command asked for about recording it, and the
//! one rule that decides where a run is recorded.
//!
//! Two variables answer it, on every command and in native code alike:
//!
//! - `CORVID_TRACE_DISABLE=1` records nothing. It wins over everything: over
//!   `CORVID_TRACE_PATH`, over the program's own `traces:` block, and over
//!   the folder a command records in. It is what someone sets to keep what
//!   people typed off the disk, so nothing may quietly record round it.
//! - `CORVID_TRACE_PATH` names the one file to record in.
//!
//! With neither, a run is recorded where the command or the program's
//! `traces:` block says. A command that writes a run's trace asks
//! [`Recording::from_environment`] first; one that cannot work without a
//! trace asks [`refuse_when_off`] and says so before it runs anything.
//!
//! `CORVID_TRACE_DISABLE` takes `1`, or `0` for recording as usual. Any
//! other value stops the command: `true` was once read as "not 1" and the
//! run was recorded, which is the opposite of what whoever wrote it meant.
//! It is not taken as `1` either, because a second spelling would record on
//! every release before this one. An empty value is an unset one. An empty
//! `CORVID_TRACE_PATH` is refused: it names no file, and a run recorded in
//! no file was once lost without a word.

use crate::tracing::{fresh_run_id, Tracer};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The variable that turns recording off.
pub const DISABLE_ENV: &str = "CORVID_TRACE_DISABLE";
/// The variable that names the one file to record in.
pub const PATH_ENV: &str = "CORVID_TRACE_PATH";

/// Where the environment says a run is recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recording {
    /// Nowhere: `CORVID_TRACE_DISABLE=1`.
    Off,
    /// In this file: `CORVID_TRACE_PATH`.
    InFile(PathBuf),
    /// Where the command or the program's `traces:` block says.
    AsUsual,
}

impl Recording {
    /// What this process's environment asks for, or the sentence that
    /// refuses a value that asks for nothing known.
    pub fn from_environment() -> Result<Self, String> {
        Self::asked_by(std::env::var_os(DISABLE_ENV), std::env::var_os(PATH_ENV))
    }

    fn asked_by(disable: Option<OsString>, path: Option<OsString>) -> Result<Self, String> {
        match disable {
            Some(value) if value == "1" => return Ok(Self::Off),
            None => {}
            Some(value) if value.is_empty() || value == "0" => {}
            Some(value) => {
                return Err(format!(
                    "`{DISABLE_ENV}` is `{}`, which is not a value it takes. Set it to `1` to record nothing, or to `0`, or remove it, to record as usual",
                    value.to_string_lossy()
                ))
            }
        }
        match path {
            None => Ok(Self::AsUsual),
            Some(path) if path.is_empty() => Err(format!(
                "`{PATH_ENV}` is set but names no file. Set it to the file to record in, or remove it. To record nothing, set `{DISABLE_ENV}` to `1`"
            )),
            Some(path) => Ok(Self::InFile(PathBuf::from(path))),
        }
    }

    /// Whether nothing is recorded.
    pub fn is_off(&self) -> bool {
        *self == Self::Off
    }

    /// The file the environment names, if it names one.
    pub fn file(&self) -> Option<&Path> {
        match self {
            Self::InFile(file) => Some(file),
            Self::Off | Self::AsUsual => None,
        }
    }

    /// The tracer of the run `run_id`, which a command would record under
    /// `usual_dir`.
    pub fn tracer(&self, usual_dir: &Path, run_id: impl Into<String>) -> Tracer {
        match self {
            Self::Off => Tracer::null(),
            Self::InFile(file) => Tracer::open_path(file, run_id),
            Self::AsUsual => Tracer::open(usual_dir, run_id),
        }
    }

    /// [`Self::tracer`], for a run with an id of its own.
    pub fn new_run(&self, usual_dir: &Path) -> Tracer {
        self.tracer(usual_dir, fresh_run_id())
    }

    /// The folder a run's trace is in, when a command would record under
    /// `usual_dir`: what the trace's way to its program starts from
    /// ([`crate::trace_directory::source_for_trace`]).
    pub fn folder(&self, usual_dir: &Path) -> PathBuf {
        match self.file().map(Path::parent) {
            None => usual_dir.to_path_buf(),
            Some(Some(folder)) if !folder.as_os_str().is_empty() => folder.to_path_buf(),
            Some(_) => PathBuf::from("."),
        }
    }
}

/// Refuse when recording is off, for `what`, which reads the trace it has
/// just made and so cannot do its work without one. Said before anything
/// runs, never found out afterwards.
pub fn refuse_when_off(what: &str) -> Result<(), String> {
    refuse_off(&Recording::from_environment()?, what)
}

fn refuse_off(recording: &Recording, what: &str) -> Result<(), String> {
    if recording.is_off() {
        return Err(format!("{what} works from the trace of a run it makes, and `{DISABLE_ENV}=1` turns traces off. Remove `{DISABLE_ENV}` to use it"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(disable: Option<&str>, path: Option<&str>) -> Result<Recording, String> {
        Recording::asked_by(disable.map(OsString::from), path.map(OsString::from))
    }

    #[test]
    fn off_wins_over_a_named_file_and_a_named_file_over_the_usual_place() {
        let named = Recording::InFile(PathBuf::from("run.jsonl"));
        assert_eq!(asked(None, None), Ok(Recording::AsUsual));
        assert_eq!(asked(None, Some("run.jsonl")), Ok(named.clone()));
        assert_eq!(asked(Some("1"), None), Ok(Recording::Off));
        assert_eq!(asked(Some("1"), Some("run.jsonl")), Ok(Recording::Off));
        assert_eq!(asked(Some("1"), Some("")), Ok(Recording::Off), "off needs no file");
        for as_usual in ["", "0"] {
            assert_eq!(asked(Some(as_usual), None), Ok(Recording::AsUsual), "`{as_usual}`");
            assert_eq!(asked(Some(as_usual), Some("run.jsonl")), Ok(named.clone()), "`{as_usual}`");
        }
    }

    #[test]
    fn a_value_that_may_mean_off_is_refused_and_never_recorded() {
        for value in ["true", "yes", "on", "TRUE", " 1", "2", "false"] {
            let refused = asked(Some(value), None).expect_err(value);
            assert!(refused.contains(DISABLE_ENV) && refused.contains(&format!("`{value}`")) && refused.contains("Set it to `1`"), "{refused}");
        }
        let refused = asked(None, Some("")).expect_err("no file is named");
        assert!(refused.contains(PATH_ENV), "{refused}");
    }

    #[test]
    fn a_run_is_recorded_where_the_environment_says() {
        let dir = tempfile::tempdir().unwrap();
        let usual = dir.path().join("target/trace");
        assert!(!Recording::Off.new_run(&usual).is_enabled());
        assert!(!usual.exists(), "nothing is made on disk when recording is off");

        let file = dir.path().join("kept/run.jsonl");
        let named = Recording::InFile(file.clone());
        assert_eq!(named.tracer(&usual, "run-1").path(), file);
        assert_eq!(named.folder(&usual), dir.path().join("kept"));
        assert!(!usual.exists(), "a named file is the only one written");
        assert_eq!(Recording::InFile(PathBuf::from("run.jsonl")).folder(&usual), PathBuf::from("."));

        assert_eq!(Recording::AsUsual.tracer(&usual, "run-1").path(), usual.join("run-1.jsonl"));
        assert_eq!(Recording::AsUsual.folder(&usual), usual);
    }

    #[test]
    fn what_needs_a_trace_is_refused_only_when_recording_is_off() {
        let refused = refuse_off(&Recording::Off, "`corvid run --record`").unwrap_err();
        assert!(refused.starts_with("`corvid run --record`") && refused.contains("CORVID_TRACE_DISABLE=1"), "{refused}");
        assert_eq!(refuse_off(&Recording::AsUsual, "x"), Ok(()));
        assert_eq!(refuse_off(&Recording::InFile(PathBuf::from("a")), "x"), Ok(()));
    }
}

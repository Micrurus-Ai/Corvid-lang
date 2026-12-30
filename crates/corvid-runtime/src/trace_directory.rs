//! Where a program's `traces:` block keeps its run traces, and for how
//! long (lineage L3b).
//!
//! A trace holds what people sent, so it is kept no longer than `keep:`:
//! files past it are deleted by [`TraceDirectory::sweep`]. The directory
//! is created private to the program's user (`private_dir`): `0700` on
//! Unix, an access list for that user alone on Windows. `corvid serve`
//! records one run per request here; `traces: none` records nothing, and
//! no directory is opened.

use crate::tracing::{fresh_run_id, Tracer};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// A `traces:` block's directory, opened private, and how long a trace
/// in it is kept.
#[derive(Debug)]
pub struct TraceDirectory {
    dir: PathBuf,
    keep: Duration,
}

impl TraceDirectory {
    /// The directory `location` names, created private to this user, keeping
    /// each trace for `keep`. Fails when the location cannot be read or made.
    pub fn open(location: &corvid_ast::DatabaseLocation, keep: Duration) -> Result<Self, String> {
        let dir = crate::tables::resolve_location(location).map(PathBuf::from).map_err(|_| match location {
            corvid_ast::DatabaseLocation::Env(name) => {
                format!("traces are kept at the directory `{name}` names, but `{name}` is not set")
            }
            corvid_ast::DatabaseLocation::Path(path) => format!("the traces location `{path}` cannot be read"),
        })?;
        crate::private_dir::make(&dir, "traces")?;
        Ok(Self { dir, keep })
    }

    /// The directory `location` names when it is there already, for a run
    /// that records nothing in it: a program told to record nowhere, or in
    /// a file of the operator's, still keeps its word on the traces it
    /// wrote before. `None`, and nothing made, when there is no directory
    /// or its variable is not set. It must be as private as one to record
    /// in, so files are never deleted from a directory that is someone
    /// else's.
    pub fn already_there(location: &corvid_ast::DatabaseLocation, keep: Duration) -> Result<Option<Self>, String> {
        match crate::tables::resolve_location(location) {
            Ok(dir) if std::fs::symlink_metadata(&dir).is_ok() => Self::open(location, keep).map(Some),
            _ => Ok(None),
        }
    }

    /// The directory each run's trace is written in.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// A new run's tracer, writing one file under the location.
    pub fn open_run(&self) -> Tracer {
        Tracer::open(&self.dir, fresh_run_id())
    }

    /// Delete the trace files older than `keep:`. Returns how many went.
    pub fn sweep(&self) -> usize {
        sweep_older_than(&self.dir, self.keep, SystemTime::now())
    }

    /// [`Self::sweep`], unless a run swept this directory within the last
    /// [`SWEEP_EVERY`]. A compiled program sweeps when it starts, and a
    /// built server starts one per request (native route handlers NR-3), as
    /// a job worker starts one per job: reading the whole directory each
    /// time would grow with every run kept. A marker file's time says when
    /// the last sweep was; two runs that sweep at once delete the same old
    /// files, which is harmless.
    pub fn sweep_when_due(&self) -> usize {
        let marker = self.dir.join(SWEEP_MARKER);
        let now = SystemTime::now();
        let recent = std::fs::metadata(&marker)
            .and_then(|meta| meta.modified())
            .is_ok_and(|swept| now.duration_since(swept).is_ok_and(|age| age < SWEEP_EVERY));
        if recent {
            return 0;
        }
        let _ = std::fs::File::create(&marker).and_then(|file| file.set_modified(now));
        sweep_older_than(&self.dir, self.keep, now)
    }
}

/// How often a compiled program sweeps its traces directory at most.
pub const SWEEP_EVERY: Duration = Duration::from_secs(60 * 60);

/// The file whose modified time records the directory's last sweep. It is
/// not a trace, so a sweep never deletes it.
const SWEEP_MARKER: &str = ".corvid-swept";

/// Delete each run under `dir` last written before `now - keep`: its
/// `.jsonl` trace and the `.values` directory of large values kept beside
/// it (large values LV-2), which belongs to that run alone. A `.values`
/// directory whose trace is already gone, left by a sweep before LV-2,
/// goes once it is as old. Returns how many runs went.
fn sweep_older_than(dir: &Path, keep: Duration, now: SystemTime) -> usize {
    let Some(cutoff) = now.checked_sub(keep) else { return 0 };
    let Ok(entries) = std::fs::read_dir(dir) else { return 0 };
    let old = |path: &Path| std::fs::metadata(path).and_then(|m| m.modified()).is_ok_and(|written| written < cutoff);
    let mut swept = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        match path.extension().and_then(|ext| ext.to_str()) {
            Some("jsonl") if old(&path) => {
                if remove_run(&path).is_ok() {
                    swept += 1;
                }
            }
            Some("values") if path.is_dir() && !path.with_extension("jsonl").exists() && old(&path) => {
                let _ = std::fs::remove_dir_all(&path);
            }
            _ => {}
        }
    }
    swept
}

/// Remove one run from its directory: its `.jsonl` trace and the
/// `.values` directory of large values kept beside it, which belongs to
/// that run alone. The error says why the trace stayed.
///
/// On Windows a file just closed can still be held for a moment by
/// another program that opened it (a scanner, an indexer), and deleting it
/// is refused until that program lets go, so the removal is tried again
/// for up to half a second before it is given up.
pub fn remove_run(trace: &Path) -> std::io::Result<()> {
    remove_trace_file(trace)?;
    let values = corvid_trace_schema::large_values::values_dir(trace);
    if values.is_dir() {
        let _ = std::fs::remove_dir_all(values);
    }
    Ok(())
}

#[cfg(windows)]
fn remove_trace_file(trace: &Path) -> std::io::Result<()> {
    const TRIES: u32 = 20;
    let mut tried = 1;
    loop {
        match std::fs::remove_file(trace) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && tried < TRIES => {
                tried += 1;
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            done => return done,
        }
    }
}

#[cfg(not(windows))]
fn remove_trace_file(trace: &Path) -> std::io::Result<()> {
    std::fs::remove_file(trace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sweep_removes_only_traces_past_their_keep() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("old.jsonl");
        let fresh = dir.path().join("fresh.jsonl");
        let other = dir.path().join("notes.txt");
        for path in [&old, &fresh, &other] {
            std::fs::write(path, b"{}").unwrap();
        }
        let two_days_ago = SystemTime::now() - Duration::from_secs(48 * 3600);
        std::fs::File::options().write(true).open(&old).unwrap().set_modified(two_days_ago).unwrap();
        std::fs::File::options().write(true).open(&other).unwrap().set_modified(two_days_ago).unwrap();
        let removed = sweep_older_than(dir.path(), Duration::from_secs(24 * 3600), SystemTime::now());
        assert_eq!(removed, 1);
        assert!(!old.exists() && fresh.exists(), "only the old trace goes");
        assert!(other.exists(), "a file that is not a trace is never touched");
    }

    /// Runs on every system, Windows included, where the access list is
    /// what makes the directory private (readiness 276).
    #[test]
    fn a_new_traces_directory_is_readable_by_its_owner_only() {
        let base = tempfile::tempdir().unwrap();
        let dir = base.path().join("traces");
        let location = corvid_ast::DatabaseLocation::Path(dir.display().to_string());
        TraceDirectory::open(&location, Duration::from_secs(60)).unwrap();
        assert!(dir.is_dir());
        assert!(!crate::private_file::others_can_read(&dir).unwrap(), "the traces directory can be read by others");
    }

    /// A run's large values go with it (large values LV-2): its `.values`
    /// directory is removed with its trace, an orphaned one past its keep
    /// goes too, and a fresh run's stays.
    #[test]
    fn the_sweep_removes_a_runs_large_values_with_it() {
        let dir = tempfile::tempdir().unwrap();
        let two_days_ago = SystemTime::now() - Duration::from_secs(48 * 3600);
        // Windows opens a directory only with backup semantics, and setting
        // its time needs the right to write attributes; a plain read-only
        // open of `gone.values` was refused with "Access is denied".
        let age = |path: &Path| {
            #[cfg(windows)]
            let file = {
                use std::os::windows::fs::OpenOptionsExt;
                const FILE_WRITE_ATTRIBUTES: u32 = 0x0100;
                const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
                std::fs::OpenOptions::new()
                    .access_mode(FILE_WRITE_ATTRIBUTES)
                    .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
                    .open(path)
                    .unwrap()
            };
            #[cfg(not(windows))]
            let file = std::fs::File::open(path).unwrap();
            file.set_modified(two_days_ago).unwrap();
        };
        let old = dir.path().join("old.jsonl");
        let fresh = dir.path().join("fresh.jsonl");
        let orphan = dir.path().join("gone.values");
        for trace in [&old, &fresh] {
            std::fs::write(trace, b"{}").unwrap();
            let values = corvid_trace_schema::large_values::values_dir(trace);
            std::fs::create_dir(&values).unwrap();
            std::fs::write(values.join("ab"), b"value").unwrap();
        }
        std::fs::create_dir(&orphan).unwrap();
        age(&old);
        age(&orphan);
        let removed = sweep_older_than(dir.path(), Duration::from_secs(24 * 3600), SystemTime::now());
        assert_eq!(removed, 1, "one run went");
        assert!(!old.exists() && !dir.path().join("old.values").exists(), "the old run's values go with it");
        assert!(fresh.exists() && dir.path().join("fresh.values").join("ab").exists(), "a fresh run keeps its values");
        assert!(!orphan.exists(), "values whose trace is gone go once they are old");
    }
}

/// How a trace kept in `trace_dir` names the program it is a run of: the
/// way from that directory to the file (`../../src/main.cor`), so the
/// project can be moved or sent to someone and its traces still replay,
/// and a trace holds no path of the machine it was made on. When there is
/// no such way (another drive, a path that cannot be resolved) it is the
/// file's full path. `corvid replay` reads either.
pub fn source_for_trace(source_path: &Path, trace_dir: &Path) -> String {
    // Each side as the file system finds it, links followed, since a reader
    // follows `..` through the real directory: on macOS `/var` is a link to
    // `/private/var`, and a way between a linked and a real path leads
    // nowhere. A directory not made yet is its nearest existing parent's
    // real path with the rest added.
    let full = |path: &Path| {
        let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let mut existing = absolute.as_path();
        let mut rest = Vec::new();
        loop {
            if let Ok(real) = std::fs::canonicalize(existing) {
                return rest.iter().rev().fold(real, |path: PathBuf, part| path.join(part));
            }
            match (existing.parent(), existing.file_name()) {
                (Some(parent), Some(name)) => {
                    rest.push(name.to_os_string());
                    existing = parent;
                }
                _ => return absolute,
            }
        }
    };
    let (source, dir) = (full(source_path), full(trace_dir));
    let (source_parts, dir_parts): (Vec<_>, Vec<_>) = (source.components().collect(), dir.components().collect());
    let shared = source_parts.iter().zip(&dir_parts).take_while(|(a, b)| a == b).count();
    // Nothing shared (another drive): there is no way from one to the other.
    if shared == 0 {
        return source.to_string_lossy().into_owned();
    }
    let mut way: Vec<String> = dir_parts[shared..].iter().map(|_| "..".to_string()).collect();
    way.extend(source_parts[shared..].iter().map(|part| part.as_os_str().to_string_lossy().into_owned()));
    way.join("/")
}

/// A program's `traces:` declaration as a compiled program embeds it
/// (lineage L5): the compiler writes it with [`traces_declaration_json`],
/// and the runtime reads it back to decide where a run is recorded.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TracesDeclaration {
    /// `traces: none`.
    Off,
    /// A `traces:` block, with the variable naming its collector when it
    /// declares `export:` (lineage L4).
    Record {
        location: corvid_ast::DatabaseLocation,
        keep_seconds: u64,
        #[serde(default)]
        export: Option<String>,
        /// The collector's credential, by secret name only (collector
        /// credentials CC-1); `None` sends none.
        #[serde(default)]
        export_auth: Option<crate::connectors::ConnectorAuthSpec>,
        /// The program's root file, as a full path on the machine that
        /// built it: each run names it by its way from the trace directory,
        /// [`declared_trace_source`]. `None` for a program with no file.
        #[serde(default)]
        source: Option<String>,
    },
}

/// The JSON a compiled program embeds for its `traces:` declaration, or
/// `None` when it declares none.
pub fn traces_declaration_json(ir: &corvid_ir::IrFile) -> Option<String> {
    let declared = match ir.traces.as_ref()? {
        corvid_ir::IrTraces::Off => TracesDeclaration::Off,
        corvid_ir::IrTraces::Record { location, keep_seconds, export, export_auth } => TracesDeclaration::Record {
            location: location.clone(),
            keep_seconds: *keep_seconds,
            export: export.clone(),
            export_auth: export_auth.as_ref().map(crate::connectors::auth_from_ir),
            source: ir.source_path.as_ref().map(|path| path.to_string_lossy().into_owned()),
        },
    };
    Some(serde_json::to_string(&declared).expect("a traces declaration serializes"))
}

/// The tracer a compiled run records with when no operator override is
/// set: nothing for `traces: none` or no declaration, else a new run under
/// the declared directory, after deleting the traces past `keep:`.
pub fn declared_tracer(declared: Option<&TracesDeclaration>) -> Result<Tracer, String> {
    match declared {
        None | Some(TracesDeclaration::Off) => Ok(Tracer::null()),
        Some(TracesDeclaration::Record { location, keep_seconds, .. }) => {
            let directory = TraceDirectory::open(location, Duration::from_secs(*keep_seconds))?;
            clear_unless_replaying(&directory);
            Ok(directory.open_run())
        }
    }
}

/// Delete the traces past `keep:` from the directory a compiled program
/// declares, for a run that records elsewhere or nowhere.
pub fn clear_declared(declared: Option<&TracesDeclaration>) -> Result<(), String> {
    let Some(TracesDeclaration::Record { location, keep_seconds, .. }) = declared else { return Ok(()) };
    if let Some(directory) = TraceDirectory::already_there(location, Duration::from_secs(*keep_seconds))? {
        clear_unless_replaying(&directory);
    }
    Ok(())
}

/// The variable that has a compiled program replay the trace it names.
pub const REPLAY_ENV: &str = "CORVID_REPLAY_TRACE_PATH";

/// Clear `directory` when a clearing is due, unless this run replays a
/// trace: the one it replays may be an old one in that directory.
fn clear_unless_replaying(directory: &TraceDirectory) {
    if std::env::var_os(REPLAY_ENV).is_none() {
        directory.sweep_when_due();
    }
}

/// How each run a compiled program records under its declared directory
/// names the program: the way from that directory to its root file, as
/// `corvid serve` and `corvid run` name it ([`source_for_trace`]). `None`
/// when nothing is recorded or the program had no file.
pub fn declared_trace_source(declared: Option<&TracesDeclaration>) -> Option<String> {
    let Some(TracesDeclaration::Record { location, keep_seconds, source: Some(source), .. }) = declared else { return None };
    let directory = TraceDirectory::open(location, Duration::from_secs(*keep_seconds)).ok()?;
    Some(source_for_trace(Path::new(source), directory.dir()))
}

#[cfg(test)]
mod declaration_tests {
    use super::*;

    /// A way between a path through a link and the real path it leads to
    /// still reaches the file, as macOS's `/var` and `/private/var` do, and
    /// so does a way into a directory not made yet.
    #[cfg(unix)]
    #[test]
    fn a_way_through_a_linked_directory_reaches_the_program() {
        let dir = tempfile::tempdir().unwrap();
        // The real directory sits deeper than the link, as `/private/var`
        // sits deeper than `/var`.
        let real = dir.path().join("deeper/still/real");
        std::fs::create_dir_all(real.join("src")).unwrap();
        std::fs::write(real.join("src/main.cor"), "").unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        for (source, traces) in [
            (real.join("src/main.cor"), link.join("traces")),
            (link.join("src/main.cor"), real.join("traces")),
            (real.join("src/main.cor"), link.join("target/trace/not-yet")),
        ] {
            let way = source_for_trace(&source, &traces);
            std::fs::create_dir_all(&traces).unwrap();
            assert!(traces.join(&way).is_file(), "`{way}` from {} reaches {}", traces.display(), source.display());
        }
    }

    #[test]
    fn a_compiled_run_sweeps_at_most_once_an_hour() {
        let dir = tempfile::tempdir().unwrap();
        let location = corvid_ast::DatabaseLocation::Path(dir.path().display().to_string());
        let directory = TraceDirectory::open(&location, Duration::from_secs(60)).unwrap();
        let old = dir.path().join("run-old.jsonl");
        let stale = SystemTime::now() - Duration::from_secs(3600);
        let write_old = || std::fs::File::create(&old).unwrap().set_modified(stale).unwrap();
        write_old();
        assert_eq!(directory.sweep_when_due(), 1, "the first run sweeps");
        write_old();
        assert_eq!(directory.sweep_when_due(), 0, "a run within the hour does not read the directory again");
        assert!(old.exists());
        let marker = dir.path().join(SWEEP_MARKER);
        std::fs::File::options().write(true).open(&marker).unwrap().set_modified(SystemTime::now() - SWEEP_EVERY).unwrap();
        assert_eq!(directory.sweep_when_due(), 1, "an hour later a run sweeps again");
    }

    /// Recording nothing does not keep old traces for ever, and does not
    /// make a directory to look in.
    #[test]
    fn a_run_that_records_elsewhere_still_clears_what_is_past_keep() {
        let dir = tempfile::tempdir().unwrap();
        let traces = dir.path().join("traces");
        let declared = |location| TracesDeclaration::Record { location, keep_seconds: 60, export: None, export_auth: None, source: None };
        let there = declared(corvid_ast::DatabaseLocation::Path(traces.display().to_string()));
        clear_declared(Some(&there)).unwrap();
        assert!(!traces.exists(), "no directory is made to clear");

        crate::private_dir::make(&traces, "traces").unwrap();
        let (old, recent) = (traces.join("run-old.jsonl"), traces.join("run-recent.jsonl"));
        std::fs::File::create(&old).unwrap().set_modified(SystemTime::now() - Duration::from_secs(3600)).unwrap();
        std::fs::write(&recent, "").unwrap();
        clear_declared(Some(&there)).unwrap();
        assert!(!old.exists() && recent.exists(), "only the trace past `keep:` goes");

        clear_declared(Some(&declared(corvid_ast::DatabaseLocation::Env("CORVID_TEST_UNSET_TRACE_DIR_KEEP".into())))).unwrap();
        clear_declared(Some(&TracesDeclaration::Off)).unwrap();
        clear_declared(None).unwrap();
    }

    #[test]
    fn no_declaration_or_none_records_nothing_and_a_block_records_under_its_location() {
        assert!(!declared_tracer(None).unwrap().is_enabled(), "no declaration: nothing written anywhere");
        assert!(!declared_tracer(Some(&TracesDeclaration::Off)).unwrap().is_enabled());
        let dir = tempfile::tempdir().unwrap();
        let traces = dir.path().join("traces");
        let declared = TracesDeclaration::Record {
            location: corvid_ast::DatabaseLocation::Path(traces.display().to_string()),
            keep_seconds: 3600,
            export: None,
            export_auth: None,
            source: None,
        };
        let text = serde_json::to_string(&declared).unwrap();
        let read: TracesDeclaration = serde_json::from_str(&text).unwrap();
        let tracer = declared_tracer(Some(&read)).unwrap();
        assert!(tracer.is_enabled());
        assert!(tracer.path().starts_with(&traces), "{}", tracer.path().display());
    }

    #[test]
    fn a_location_whose_variable_is_unset_is_refused_by_name() {
        let declared = TracesDeclaration::Record {
            location: corvid_ast::DatabaseLocation::Env("CORVID_TEST_UNSET_TRACE_DIR_L5".into()),
            keep_seconds: 3600,
            export: None,
            export_auth: None,
            source: None,
        };
        let Err(error) = declared_tracer(Some(&declared)) else { panic!("an unset location must be refused") };
        assert!(error.contains("CORVID_TEST_UNSET_TRACE_DIR_L5"), "{error}");
    }

    #[test]
    fn a_trace_that_cannot_be_removed_says_why() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("run-gone.jsonl");
        let error = remove_run(&gone).expect_err("a trace that is not there cannot be removed");
        assert_eq!(error.kind(), std::io::ErrorKind::NotFound);

        let kept = dir.path().join("run-kept.jsonl");
        std::fs::write(&kept, "{}\n").unwrap();
        let values = corvid_trace_schema::large_values::values_dir(&kept);
        std::fs::create_dir_all(&values).unwrap();
        remove_run(&kept).expect("a closed trace is removed");
        assert!(!kept.exists() && !values.exists(), "the trace and its large values are gone");
    }
}

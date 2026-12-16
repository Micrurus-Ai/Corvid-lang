//! This build reads what every earlier release wrote
//! (`docs/proposals/upgrades-without-pain.md`, slice 2; the promise is in
//! `docs/stability.md`, "Your data").
//!
//! `tests/compatibility/releases/<release>/` holds what that release's
//! published binary wrote when it ran the fixed program in
//! `tests/compatibility/program`: a SQLite database with one row, the
//! migration and migration state that made it, two traces, and the line
//! each run printed. `scripts/capture_compatibility.sh` writes a
//! directory; nothing in one is edited by hand.
//!
//! For every release in the collection, this build must:
//! - find the database's migration applied, with no drift;
//! - find the row that release stored (its key is taken, and the table
//!   counts one row);
//! - replay each trace to the line that release printed, timestamp and all.
//!
//! A release this build cannot read fails here, on the change that broke
//! it.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PROVIDER_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "OPENAI_COMPAT_API_KEY", "GEMINI_API_KEY", "CORVID_MODEL", "CORVID_ANSWERS"];

fn collection() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().and_then(Path::parent).expect("the repository").join("tests").join("compatibility")
}

fn releases() -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(collection().join("releases"))
        .expect("tests/compatibility/releases")
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    found.sort();
    found
}

fn copy_into(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_into(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The fixed program in a fresh directory, with what `release` wrote put
/// where that release left it.
fn project_as_left_by(release: &Path) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy_into(&collection().join("program"), dir.path());
    std::fs::copy(release.join("ledger.sqlite"), dir.path().join("ledger.sqlite")).unwrap();
    copy_into(&release.join("migrations"), &dir.path().join("migrations"));
    std::fs::create_dir_all(dir.path().join("target")).unwrap();
    std::fs::copy(release.join("corvid-migrations.json"), dir.path().join("target").join("corvid-migrations.json")).unwrap();
    dir
}

fn corvid(dir: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(args).current_dir(dir);
    for key in PROVIDER_KEYS {
        command.env_remove(key);
    }
    command.output().unwrap()
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn name(release: &Path) -> String {
    release.file_name().unwrap().to_string_lossy().to_string()
}

#[test]
fn the_collection_holds_every_release_so_far() {
    let held: Vec<String> = releases().iter().map(|release| name(release)).collect();
    for release in ["v0.2.0", "v0.2.1", "v0.2.2", "v0.2.3", "v0.2.4"] {
        assert!(held.iter().any(|held| held == release), "{release} is not in tests/compatibility/releases: {held:?}");
    }
}

#[test]
fn each_releases_database_is_found_migrated_and_its_row_is_read() {
    for release in releases() {
        let dir = project_as_left_by(&release);
        let status = corvid(dir.path(), &["migrate", "status", "--details", "--program", "src/main.cor"]);
        let said = text(&status);
        assert!(status.status.success(), "{}: migrate status failed:\n{said}", name(&release));
        assert!(said.contains("drift_count: 0") && said.contains("status:applied"), "{}: the migration is not found applied:\n{said}", name(&release));

        // The program tries to keep note 1 again. It is refused because
        // the row that release stored has that key, and the count reads
        // one row: both come from the release's own database.
        let read = corvid(dir.path(), &["run", "--target", "interp"]);
        let said = text(&read);
        assert!(read.status.success(), "{}: running against the stored database failed:\n{said}", name(&release));
        assert!(said.contains("note 1 was already kept") && said.contains("; 1 in all"), "{}: the stored row was not read:\n{said}", name(&release));
    }
}

#[test]
fn each_releases_traces_replay_to_the_line_that_release_printed() {
    for release in releases() {
        let dir = project_as_left_by(&release);
        for run in ["1", "2"] {
            let trace = release.join("traces").join(format!("{run}.jsonl"));
            let printed = std::fs::read_to_string(release.join("expected").join(format!("{run}.txt"))).unwrap();
            let printed = printed.trim();
            assert!(!printed.is_empty(), "{}: no recorded line for run {run}", name(&release));
            // A release before traces named their program is told which.
            let replayed = corvid(dir.path(), &["replay", trace.to_str().unwrap(), "--source", "src/main.cor"]);
            let said = text(&replayed);
            assert!(replayed.status.success(), "{} run {run}: replay failed:\n{said}", name(&release));
            assert!(said.contains(printed), "{} run {run}: replay did not print what the release printed.\nrelease: {printed}\nreplay:\n{said}", name(&release));
        }
    }
}

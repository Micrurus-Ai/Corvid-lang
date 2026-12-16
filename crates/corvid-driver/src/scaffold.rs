//! Project-scaffolding helpers — `corvid new <name>` creates a minimal
//! Corvid project directory with `corvid.toml`, `src/main.cor`, and
//! a starter `.gitignore`.
//!
//! Extracted from `lib.rs` as part of Phase 20i responsibility
//! decomposition (20i-audit-driver-c).

use std::path::{Path, PathBuf};

pub(crate) use corvid_std::BUNDLED_STD;

/// Scaffold a new Corvid project at `<name>/` under the current directory.
pub fn scaffold_new(name: &str) -> anyhow::Result<PathBuf> {
    scaffold_new_in(&std::env::current_dir()?, name)
}

/// Scaffold with the opt-in Python tool template (slice 47a:
/// `corvid new --with-python-tools`). The DEFAULT scaffold is
/// pure Corvid — the hello-world runs an executing stdlib surface,
/// not a PyO3 round-trip.
pub fn scaffold_new_with_python(name: &str) -> anyhow::Result<PathBuf> {
    let root = scaffold_new(name)?;
    write_python_tool_template(&root)?;
    Ok(root)
}

pub(crate) fn write_python_tool_template(root: &Path) -> anyhow::Result<()> {
    std::fs::write(
        root.join("tools.py"),
        r#"# Implement your Corvid tools here.
from corvid_runtime import tool


@tool("echo")
async def echo(message: str) -> str:
    return message
"#,
    )?;
    std::fs::write(
        root.join("src").join("python_tools_example.cor"),
        r#"# Example: a tool implemented in Python (tools.py).
# Run with: corvid run src/python_tools_example.cor "Hello"

tool echo(message: String) -> String

agent main(name: String) -> String:
    return echo(name)
"#,
    )?;
    Ok(())
}

/// Scaffold a new Corvid project named `<name>` under `parent`.
pub fn scaffold_new_in(parent: &Path, name: &str) -> anyhow::Result<PathBuf> {
    let root = parent.join(name);
    if root.exists() {
        anyhow::bail!("directory `{}` already exists", root.display());
    }
    std::fs::create_dir_all(root.join("src"))?;
    // A model Ollama has on this computer is named in the new project's
    // file, so questions nobody recorded are answered by it. Finding one
    // only writes a line the developer reads; with none, the line is
    // there as a comment.
    let unrecorded = match corvid_runtime::llm::local_models_found::first_local_model() {
        Some(model) => format!(
            "# A question with no recorded answer is asked of this model, which Ollama\n# runs on this computer with no key. Remove the line to answer from\n# recordings only.\nunrecorded = \"{model}\"\n"
        ),
        None => "# To answer questions nobody recorded with a model on this computer (through\n# Ollama, with no key), uncomment this line and name a model Ollama has:\n# unrecorded = \"ollama:llama3.2\"\n".to_string(),
    };
    std::fs::write(
        root.join("corvid.toml"),
        format!(
            r#"name = "{name}"
version = "0.1.0"

[io]
# Read and write files within this project.
root = "."

[http]
# Add the hosts your app may contact.
allow = []

[models]
# "recorded" answers model calls from `answers/`, offline and free, so the
# starter's AI step runs with no account. Change it to "live" and set a
# provider's key (such as ANTHROPIC_API_KEY) to ask a model; record new
# answers with `corvid run --live --record`.
answers = "recorded"
{unrecorded}"#
        ),
    )?;
    std::fs::write(root.join(".gitignore"), "/target\n__pycache__/\n*.pyc\n")?;
    std::fs::write(root.join("src").join("main.cor"), STARTER_MAIN)?;
    std::fs::create_dir_all(root.join("answers"))?;
    std::fs::write(root.join("answers").join("summarize.jsonl"), STARTER_ANSWERS)?;
    Ok(root)
}

/// The starter's program: a greeting, an AI step (B21), and a test of the
/// AI step that `corvid test` answers from the recorded answers.
pub(crate) const STARTER_MAIN: &str = r#"import "std:time" use time_now_utc

type Summary:
    text: String
    urgent: Bool

prompt summarize(notes: String) -> Summary:
    """
    Summarize these notes in one sentence and say whether anything is urgent: {notes}
    """

agent greet(name: String) -> String:
    now = time_now_utc()
    return "Hello, " + name + "! It is " + now.iso

agent main() -> String:
    summary = summarize("Report due Friday. Call the bank. Buy milk.")
    return greet("Corvid") + "\nSummary: " + summary.text

test notes_with_a_deadline_are_urgent:
    summary = summarize("Report due Friday. Call the bank. Buy milk.")
    assert summary.urgent
"#;

/// The starter's recorded answer, a real model's reply to the question
/// `summarize` asks in `STARTER_MAIN`. A test runs the starter and checks
/// the question matches what the prompt actually sends.
pub(crate) const STARTER_ANSWERS: &str = concat!(
    r#"{"asked": "Summarize these notes in one sentence and say whether anything is urgent: \"Report due Friday. Call the bank. Buy milk.\"", "answer": {"text": "The report is due Friday, and you also need to call the bank and buy milk.", "urgent": true}}"#,
    "\n"
);

/// Locate the system stdlib directory shipped alongside the corvid binary.
/// The Corvid import resolver is purely relative to the importing `.cor`
/// file, so `std/` must be vendored into each project that uses it. This
/// helper finds the source copy in two places, in order:
///
/// 1. `$CORVID_HOME/std` — explicit override set by the installer.
/// 2. `<exe-dir>/../std` — the layout produced by the install bootstrap
///    (`~/.corvid/bin/corvid` → `~/.corvid/std`).
///
/// Returns `None` when neither candidate resolves to a directory.
pub fn find_std_source() -> Option<PathBuf> {
    if let Ok(home) = std::env::var("CORVID_HOME") {
        let candidate = PathBuf::from(home).join("std");
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    let exe = std::env::current_exe().ok()?;
    let candidate = exe.parent()?.parent()?.join("std");
    candidate.is_dir().then_some(candidate)
}

/// Copy the system stdlib into a fresh project so `import "./std/foo"`
/// works without users having to clone the language repository. When
/// installed modules are missing, use the compiler's bundled versions
/// together and preserve any additional modules from the installation.
///
/// **Vendored location.** `std/` is dropped into `<project>/src/std/`,
/// not `<project>/std/`. The reason is Corvid's import resolver is
/// purely relative to the importing file (per
/// `crates/corvid-resolve/`'s lookup rules): `import "./std/effects"`
/// from `src/main.cor` resolves to `src/std/effects.cor`, NOT to a
/// project-root-relative path. Vendoring into `project/std/` left
/// every fresh `corvid new` project broken at first import —
/// surfaced by the corvid-installer maintainer's
/// `LIVE-TEST-GAPS.md` Gap #1 (handoff at
/// `docs/meta/corvid-installer-sync-handoff.md`) with the one-line
/// fix the maintainer literally wrote. Integration test
/// `vendor_std_from_corvid_new_scaffold_lets_src_main_import_std_effects`
/// in this file's `#[cfg(test)] mod tests` block catches the
/// regression by running the full scaffold + import + check
/// round-trip.
pub fn vendor_std(project_root: &Path) -> anyhow::Result<VendorOutcome> {
    let dst = project_root.join("src").join("std");
    if dst.exists() {
        return Ok(VendorOutcome::AlreadyPresent);
    }
    if let Some(src) = find_std_source() {
        vendor_std_from(&src, &dst)?;
        if BUNDLED_STD.iter().all(|(name, _)| src.join(name).is_file()) {
            return Ok(VendorOutcome::Vendored(src));
        }
    }
    std::fs::create_dir_all(&dst)?;
    for &(name, bytes) in BUNDLED_STD {
        std::fs::write(dst.join(name), bytes)?;
    }
    Ok(VendorOutcome::Bundled)
}

/// What [`vendor_std`] did (slice 47b — the silent no-op became a
/// distinguishable outcome so callers can warn loudly).
#[derive(Debug)]
pub enum VendorOutcome {
    /// Copied the stdlib from this source directory.
    Vendored(PathBuf),
    /// `src/std/` already exists — nothing to do.
    AlreadyPresent,
    /// Installed modules were missing. Copied the compiler's own standard library.
    Bundled,
}

/// Slice 47b: refresh a project's vendored `src/std/` from the
/// install's stdlib — the migration path for projects vendored
/// from an older install (`corvid upgrade refresh-std`). Local
/// edits to `src/std/` are OVERWRITTEN for modules that changed
/// upstream (the vendored stdlib is not a user-edit surface; git
/// history preserves anything lost).
pub fn refresh_vendored_std(project_root: &Path) -> anyhow::Result<StdRefreshReport> {
    let Some(src) = find_std_source() else {
        anyhow::bail!(
            "no stdlib source found — set CORVID_HOME to your Corvid \
             install directory (the one containing `std/`) or reinstall"
        );
    };
    let dst = project_root.join("src").join("std");
    std::fs::create_dir_all(&dst)?;
    let mut report = StdRefreshReport::default();
    for entry in std::fs::read_dir(&src)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let from = entry.path();
        let to = dst.join(&name);
        let new_bytes = std::fs::read(&from)?;
        match std::fs::read(&to) {
            Ok(old_bytes) if old_bytes == new_bytes => report.unchanged.push(name),
            Ok(_) => {
                std::fs::write(&to, &new_bytes)?;
                report.updated.push(name);
            }
            Err(_) => {
                std::fs::write(&to, &new_bytes)?;
                report.added.push(name);
            }
        }
    }
    report.source = src;
    Ok(report)
}

/// What [`refresh_vendored_std`] changed.
#[derive(Debug, Default)]
pub struct StdRefreshReport {
    pub source: PathBuf,
    pub added: Vec<String>,
    pub updated: Vec<String>,
    pub unchanged: Vec<String>,
}

/// Recursive directory copy used by [`vendor_std`]. Exposed separately so
/// tests can drive it without touching `$CORVID_HOME` or the executable
/// path (both of which are process-global and racy under parallel tests).
pub fn vendor_std_from(src: &Path, dst: &Path) -> anyhow::Result<()> {
    copy_dir_recursive(src, dst)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_recursive(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

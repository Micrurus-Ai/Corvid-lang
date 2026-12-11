//! Miscellaneous CLI dispatch surfaces — one-off commands too
//! small for their own per-topic modules:
//!
//! - [`cmd_new`] scaffolds a fresh project skeleton.
//! - [`cmd_check`] runs the compile pipeline up to typecheck and
//!   surfaces diagnostics without producing artifacts.
//! - [`cmd_repl`] launches the interactive REPL.
//! - [`cmd_effect_diff`] compares the effect profile of two
//!   revisions of a source file.
//! - [`cmd_add_dimension`] registers a custom-dimension entry in
//!   `corvid.toml`.
//! - [`cmd_routing_report`] renders the routing health report
//!   from local trace files.

use anyhow::{Context, Result};
use corvid_driver::{
    diff_snapshots, load_corvid_config_for, render_all_pretty,
    render_all_pretty_warnings,
    render_effect_diff, scaffold_new, snapshot_revision,
};
use std::path::{Path, PathBuf};

use crate::routing_report::{
    build_report, render_report as render_routing_report, RoutingReportOptions,
};

pub(crate) fn cmd_new(name: &str, with_python_tools: bool, web: bool) -> Result<u8> {
    let root = if with_python_tools {
        corvid_driver::scaffold_new_with_python(name).context("failed to scaffold project")?
    } else {
        scaffold_new(name).context("failed to scaffold project")?
    };
    let board = name == "board" && !web && !with_python_tools;
    if board {
        const SOURCE: &str = include_str!("../../../../examples/project_board/src/main.cor");
        const MIGRATION: &str = include_str!("../../../../examples/project_board/migrations/001_create_card.sql");
        std::fs::write(root.join("src/main.cor"), SOURCE)?;
        std::fs::create_dir(root.join("migrations"))?;
        std::fs::write(root.join("migrations/001_create_card.sql"), MIGRATION)?;
        std::fs::write(root.join("README.md"), include_str!("../../../../examples/project_board/README.md"))?;
    } else if web {
        std::fs::write(root.join("src/main.cor"), include_str!("web_starter.cor"))?;
    }
    // The board starter calls no model, so the AI starter's recorded
    // answers would only puzzle someone reading the project. The web
    // starter keeps them: its page shows the same AI step, answered from
    // them with no account or key (first run without an API key, F3b).
    if board {
        drop_recorded_answers(&root)?;
    }
    println!("created new Corvid project at `{}`", root.display());
    println!("\nNext steps:");
    println!("  cd {name}");
    println!("  corvid check");
    if board {
        // Each line is a command that works as printed on this computer
        // with no account anywhere: the board needs someone signed in,
        // and `--dev-sign-in` is the sign-in that needs no provider.
        println!("  corvid migrate up");
        println!("  corvid run src/main.cor --target interp");
        println!("  corvid serve --dev-sign-in");
        println!("
Then open http://127.0.0.1:8080/auth/dev, type a name and tick `editor`.");
    } else if web {
        println!("  corvid test src/main.cor");
        println!("  corvid serve src/main.cor --listen 127.0.0.1:8080");
    } else {
        println!("  corvid run");
    }
    println!();
    if with_python_tools {
        println!("Try the Python tool defined in `tools.py`:");
        println!("  corvid run src/python_tools_example.cor \"Hello\"");
    }
    Ok(0)
}

/// Removes the AI starter's recorded answers from a starter that calls no
/// model: its `answers/` folder and the `[models]` table in `corvid.toml`.
fn drop_recorded_answers(root: &Path) -> Result<()> {
    let answers = root.join("answers");
    if answers.is_dir() {
        std::fs::remove_dir_all(&answers).with_context(|| format!("remove `{}`", answers.display()))?;
    }
    let config = root.join("corvid.toml");
    let text = std::fs::read_to_string(&config)?;
    let kept = match text.find("
[models]") {
        Some(start) => {
            let rest = &text[start + 1..];
            let end = rest[1..].find("
[").map(|next| start + 1 + next + 2).unwrap_or(text.len());
            format!("{}{}", &text[..start + 1], &text[end..])
        }
        None => text,
    };
    std::fs::write(&config, kept.trim_end().to_string() + "
")?;
    Ok(())
}

pub(crate) fn cmd_check(file: &Path) -> Result<u8> {
    let source = std::fs::read_to_string(file)
        .with_context(|| format!("cannot read `{}`", file.display()))?;
    if let Some(code) = fail_on_skill_label_violations(file) {
        return Ok(code);
    }
    let config = load_corvid_config_for(file);
    let result = corvid_driver::analyze_with_config_at_path(&source, file, config.as_ref());
    // Self-trial round 4 Gap A — surface warnings BEFORE the
    // success/error branch so a reviewer sees them even when the
    // source compiles cleanly. Pre-fix these were silently dropped
    // and reviewers had no signal that e.g. `schedule "0 9 * * *"
    // -> daily_summary()` parses but won't fire on v1.0.
    if !result.warnings.is_empty() {
        eprint!(
            "{}",
            render_all_pretty_warnings(&result.warnings, file, &source)
        );
    }
    if result.ok() {
        if result.warnings.is_empty() {
            println!("ok: {} — no errors", file.display());
        } else {
            println!(
                "ok: {} — no errors ({} warning(s) above)",
                file.display(),
                result.warnings.len()
            );
        }
        Ok(0)
    } else {
        eprint!("{}", render_all_pretty(&result.diagnostics, file, &source));
        Ok(1)
    }
}


pub(crate) fn cmd_repl() -> Result<u8> {
    corvid_repl::Repl::run_stdio().context("failed to run `corvid repl`")?;
    Ok(0)
}


// ------------------------------------------------------------
// Verification suites — effect-system spec, custom dimensions,
// adversarial bypass generation
// ------------------------------------------------------------


// ------------------------------------------------------------
// Effect-diff tool
// ------------------------------------------------------------

pub(crate) fn cmd_effect_diff(before: &str, after: &str) -> Result<u8> {
    let before_path = PathBuf::from(before);
    let after_path = PathBuf::from(after);
    println!(
        "corvid effect-diff {} -> {}\n",
        before_path.display(),
        after_path.display(),
    );
    let before_snap = snapshot_revision(&before_path)
        .with_context(|| format!("failed to snapshot `{}`", before_path.display()))?;
    let after_snap = snapshot_revision(&after_path)
        .with_context(|| format!("failed to snapshot `{}`", after_path.display()))?;
    let diff = diff_snapshots(&before_snap, &after_snap);
    print!("{}", render_effect_diff(&diff));
    // Exit 1 when the diff is non-empty so CI can gate on
    // "unexpected effect-shape drift" if the user wants it.
    let any_change = !diff.added.is_empty() || !diff.removed.is_empty() || !diff.changed.is_empty();
    Ok(if any_change { 1 } else { 0 })
}

// ------------------------------------------------------------
// Dimension registry client
// ------------------------------------------------------------

pub(crate) fn cmd_add_dimension(spec: &str, registry: Option<&str>) -> Result<u8> {
    let project_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    println!("corvid add-dimension {spec}\n");
    let outcome = corvid_driver::install_dimension_with_registry(spec, &project_dir, registry)?;
    match outcome {
        corvid_driver::AddDimensionOutcome::Added { name, target } => {
            println!("installed `{name}` into {}", target.display());
            println!("run `corvid test dimensions` to re-verify every dimension.");
            Ok(0)
        }
        corvid_driver::AddDimensionOutcome::Rejected { reason } => {
            eprintln!("rejected: {reason}");
            Ok(1)
        }
    }
}


pub(crate) fn cmd_routing_report(
    trace_dir: Option<&Path>,
    since: Option<&str>,
    since_commit: Option<&str>,
    json: bool,
) -> Result<u8> {
    let trace_dir = trace_dir.unwrap_or_else(|| Path::new("target/trace"));
    let report = build_report(RoutingReportOptions {
        trace_dir,
        since,
        since_commit,
    })?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print!("{}", render_routing_report(&report));
    }
    Ok(if report.healthy { 0 } else { 1 })
}

/// Re-verify every vendored skill's capability label before
/// check/run — the second half of the label's enforcement contract:
/// a skill edited past what the user consented to fails loudly here,
/// naming the exceeded dimension. Returns Some(exit_code) when
/// violations block the command.
pub(crate) fn fail_on_skill_label_violations(source_file: &std::path::Path) -> Option<u8> {
    let root = corvid_driver::load_corvid_config_with_path_for(source_file)
        .map(|(toml_path, _)| toml_path.parent().map(|p| p.to_path_buf()))
        .flatten()?;
    let violations = corvid_driver::skills::verify_project_skills(&root);
    if violations.is_empty() {
        return None;
    }
    eprintln!(
        "skill capability label violation(s) — a vendored skill does more than the label \
         you consented to:"
    );
    for violation in &violations {
        eprintln!("  {violation}");
    }
    eprintln!(
        "fix the skill source, or update its skill.toml label and re-review what it may do."
    );
    Some(1)
}

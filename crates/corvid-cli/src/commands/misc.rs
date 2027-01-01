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
    render_effect_diff, scaffold_new, show_warnings, snapshot_revision,
};
use std::path::{Path, PathBuf};

use crate::routing_report::{
    build_report, render_report as render_routing_report, RoutingReportOptions,
};

/// The model the project at `root` names for questions nobody recorded,
/// read from its `corvid.toml` by the function a run reads it with.
fn named_local_model(root: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(root.join("corvid.toml")).ok()?;
    let config: corvid_types::CorvidConfig = toml::from_str(&text).ok()?;
    config.models.unrecorded_model().ok().flatten().map(str::to_string)
}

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
        std::fs::write(
            root.join("migrations/002_create_selection.sql"),
            include_str!("../../../../examples/project_board/migrations/002_create_selection.sql"),
        )?;
        std::fs::write(
            root.join("migrations/003_create_reply.sql"),
            include_str!("../../../../examples/project_board/migrations/003_create_reply.sql"),
        )?;
        std::fs::write(root.join("README.md"), include_str!("../../../../examples/project_board/README.md"))?;
    } else if web {
        std::fs::write(root.join("src/main.cor"), include_str!("web_starter.cor"))?;
    }
    // Each starter keeps the recorded answers its own program asks for, so
    // its AI step runs with no account or key (first run without an API
    // key, F3b). The board plans one goal into cards; the AI starter's
    // summary would only puzzle someone reading the project.
    if board {
        std::fs::remove_file(root.join("answers/summarize.jsonl")).context("remove the AI starter's recorded answer")?;
        std::fs::write(root.join("answers/plan.jsonl"), include_str!("../../../../examples/project_board/answers/plan.jsonl"))?;
        std::fs::write(
            root.join("answers/next_step.jsonl"),
            include_str!("../../../../examples/project_board/answers/next_step.jsonl"),
        )?;
    }
    // A board is left ready to serve: its local database made from its
    // own migrations, and its two cards added. If that fails the project
    // is still there, and the steps to run by hand are printed.
    let prepared = if board { Some(super::board_setup::prepare(&root)) } else { None };
    match &prepared {
        Some(Ok(())) => println!("created new Corvid project at `{}`, with its local database and two cards to start with", root.display()),
        Some(Err(why)) => {
            println!("created new Corvid project at `{}`", root.display());
            println!("\nIts database and starting cards were not set up: {why}");
        }
        None => println!("created new Corvid project at `{}`", root.display()),
    }
    // Say so when the new project names a local model: which model
    // answers a person is never a thing found out later.
    if let Some(model) = named_local_model(&root) {
        println!("\nA local model is running here ({model}). Questions nobody recorded are answered by it: see `unrecorded` in corvid.toml. Recorded answers are still used first.");
    }
    println!("\nNext steps:");
    println!("  cd {name}");
    if board {
        // Each line is a command that works as printed on this computer
        // with no account anywhere: the board needs someone signed in,
        // and `--dev-sign-in` is the sign-in that needs no provider.
        if matches!(prepared, Some(Err(_))) {
            for step in super::board_setup::STEPS {
                println!("  corvid {}", step.join(" "));
            }
        }
        println!("  corvid serve --dev-sign-in");
        println!("
Then open http://127.0.0.1:8080 and, on the sign-in page, tick `editor`.");
    } else if web {
        println!("  corvid check");
        println!("  corvid test src/main.cor");
        println!("  corvid serve src/main.cor --listen 127.0.0.1:8080");
    } else {
        println!("  corvid check");
        println!("  corvid run");
    }
    println!();
    if with_python_tools {
        println!("Try the Python tool defined in `tools.py`:");
        println!("  corvid run src/python_tools_example.cor \"Hello\"");
    }
    Ok(0)
}

/// What `corvid check --native` adds for a program with no errors: every
/// thing the check before a build finds that native code cannot run yet,
/// in the words `corvid run` and `corvid build` give, or that it found
/// none. The list is the check's, so a program it passes can still be
/// refused by code generation; `corvid run` then runs it on the
/// interpreter and asks for a report.
fn show_what_native_code_cannot_run(file: &Path, source: &str, config: Option<&corvid_types::CorvidConfig>) {
    let Some(ir) = corvid_driver::compile_checked_at_path(source, file, config).1 else {
        return;
    };
    let refusals = corvid_driver::native_refusals_in_words(&ir, file, source);
    // A line the build asks for before anything else, so it is said here
    // too.
    let undeclared = corvid_driver::undeclared_python(&ir, config);
    if refusals.is_empty() {
        match undeclared {
            None => println!("native code: nothing found in this program that it cannot run"),
            Some(line) => println!("native code can run this program once `corvid.toml` says which Python it uses. {line}"),
        }
        return;
    }
    println!("native code cannot run this program yet; `corvid run` runs it on the interpreter. What it cannot run:");
    for refusal in refusals {
        println!("  - {refusal}");
    }
    if let Some(line) = undeclared {
        println!("  - {line}");
    }
}

pub(crate) fn cmd_check(file: &Path, native: bool) -> Result<u8> {
    let source = std::fs::read_to_string(file)
        .with_context(|| format!("cannot read `{}`", file.display()))?;
    if let Some(code) = fail_on_skill_label_violations(file) {
        return Ok(code);
    }
    let config = load_corvid_config_for(file);
    let result = corvid_driver::analyze_with_config_at_path(&source, file, config.as_ref());
    // Warnings come before the success or error line, so they are seen
    // even when the source compiles cleanly.
    show_warnings(&result.warnings, file, &source);
    if result.ok() {
        if result.warnings.is_empty() {
            println!("ok: {} — no errors", file.display());
        } else {
            println!(
                "ok: {} — no errors ({} above)",
                file.display(),
                corvid_ast::counted(result.warnings.len(), "warning")
            );
        }
        if native {
            show_what_native_code_cannot_run(file, &source, config.as_ref());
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
    // A `corvid.toml` that cannot be read stops the command here, naming
    // it, rather than skipping the skills check as if there were no project.
    let project = match corvid_driver::project_config_for(source_file) {
        Ok(project) => project,
        Err(unreadable) => {
            eprintln!("error: {unreadable}");
            return Some(1);
        }
    };
    let root = project.and_then(|(toml_path, _)| toml_path.parent().map(|p| p.to_path_buf()))?;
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

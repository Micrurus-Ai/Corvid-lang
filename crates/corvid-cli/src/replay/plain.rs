//! Plain replay CLI wire.

use std::path::{Path, PathBuf};

use anyhow::Result;
use corvid_driver::{run_replay_from_source, ReplayMode};
use corvid_trace_schema::TraceEvent;

pub(super) fn plain_replay_live(
    trace: &Path,
    source: Option<&Path>,
    events: &[TraceEvent],
) -> Result<u8> {
    let source_path = resolve_source_path(trace, source, events)?;

    eprintln!();
    eprintln!("plain replay mode");
    eprintln!("    source:   {}", source_path.display());
    eprintln!("    compiling source and substituting recorded responses...");
    eprintln!();

    let outcome = run_replay_from_source(trace, &source_path, ReplayMode::Plain)?;
    if let Some(err) = outcome.result_error {
        anyhow::bail!("plain replay failed for agent `{}`: {err}", outcome.agent_name);
    }
    if let Some(value) = outcome.result_value {
        println!("replay completed: agent `{}` -> {value}", outcome.agent_name);
    } else {
        println!("replay completed: agent `{}`", outcome.agent_name);
    }
    Ok(0)
}

/// The program a trace is a run of: `--source` when given, or the path
/// the trace's header names, read from the trace file's directory when
/// it is not absolute.
pub(super) fn resolve_source_path(
    trace: &Path,
    source: Option<&Path>,
    events: &[TraceEvent],
) -> Result<PathBuf> {
    if let Some(source) = source {
        return Ok(source.to_path_buf());
    }
    let Some(named) = source_named_in(trace, events) else {
        anyhow::bail!(
            "this trace does not name the program it is a run of, so say which: `corvid replay {} --source <FILE>`. A trace made by `corvid run` or `corvid serve` names it; this one was made another way or by an older Corvid.",
            trace.display()
        );
    };
    Ok(named)
}

/// The program a trace's header names, read from the trace file's
/// directory when it is not absolute.
pub(crate) fn source_named_in(trace: &Path, events: &[TraceEvent]) -> Option<PathBuf> {
    let recorded = events.iter().find_map(|event| match event {
        TraceEvent::SchemaHeader {
            source_path: Some(path),
            ..
        } => Some(path.as_str()),
        _ => None,
    })?;
    let path = PathBuf::from(recorded);
    if path.is_absolute() {
        return Some(path);
    }
    Some(trace.parent()?.join(path))
}

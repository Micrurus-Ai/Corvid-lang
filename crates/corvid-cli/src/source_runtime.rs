//! The runtime `corvid test` and `corvid eval` run a source file's checks
//! on: no person to ask (a check declares its approvals, and one that
//! does not is stopped with what to write), a trace under `target/trace`
//! beside the file, and
//! model calls answered by the one wiring every command uses
//! (`corvid_driver::apply_model_wiring`). It replaces two hand-copied,
//! older versions of that wiring, which lacked the OpenAI-compatible
//! adapter and B21's recorded answers.

use corvid_driver::{apply_model_wiring, Runtime};
use corvid_runtime::approvals::UndeclaredCheckApprover;
use corvid_runtime::llm::recorded::RecordedAnswers;
use corvid_runtime::trace_switch::Recording;
use std::path::Path;
use std::sync::Arc;

/// The runtime for checks of `path`, answering prompts from `answers`
/// when given, before any provider.
///
/// It reaches what `corvid run` reaches: the project's file root, HTTP
/// allowlist, embedder and MCP servers are installed by the one function
/// `corvid run` uses.
pub(crate) fn source_runtime(path: &Path, answers: Option<Arc<RecordedAnswers>>) -> anyhow::Result<Runtime> {
    // The one rule `corvid run` uses, so a project has one trace folder:
    // `target/trace` at its root, not one beside each source file.
    // `CORVID_TRACE_DISABLE` and `CORVID_TRACE_PATH` are read as it reads them.
    let trace_dir = corvid_driver::trace_dir_for(path);
    let recording = Recording::from_environment().map_err(corvid_driver::refused::refused)?;
    let builder = Runtime::builder()
        .approver(Arc::new(UndeclaredCheckApprover))
        .tracer(recording.new_run(&trace_dir));
    let builder = corvid_driver::apply_project_policies(builder, path)?;
    // A test that takes a fallback for an unrecorded prompt often means
    // to, so one that checks the answer is told nothing; any other is
    // told the question and the line to paste.
    //
    // `corvid test` and `corvid eval` are test runs by what they are, so
    // the model and tool stand-ins are honoured without the line a plain
    // run says. `CORVID_APPROVE_AUTO` is not read: a check declares its
    // approvals in source (`approvals: approve all`).
    let switches = corvid_runtime::test_switches::decide(&corvid_runtime::test_switches::MadeFor::test_command())
        .map_err(|refusal| corvid_driver::refused::refused(refusal.to_string()))?;
    Ok(apply_model_wiring(builder, answers, &switches).build().with_fallback_notices_held_for_tests())
}

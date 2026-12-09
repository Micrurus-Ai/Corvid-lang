//! The runtime `corvid test` and `corvid eval` run a source file's checks
//! on: no person to ask (a check declares its approvals, and one that
//! does not is stopped with what to write), a trace under `target/trace`
//! beside the file, and
//! model calls answered by the one wiring every command uses
//! (`corvid_driver::apply_model_wiring`). It replaces two hand-copied,
//! older versions of that wiring, which lacked the OpenAI-compatible
//! adapter and B21's recorded answers.

use corvid_driver::{apply_model_wiring, Runtime, Tracer};
use corvid_runtime::approvals::UndeclaredCheckApprover;
use corvid_runtime::llm::recorded::RecordedAnswers;
use std::path::Path;
use std::sync::Arc;

/// The runtime for checks of `path`, answering prompts from `answers`
/// when given, before any provider.
pub(crate) fn source_runtime(path: &Path, answers: Option<Arc<RecordedAnswers>>) -> Runtime {
    let trace_dir = path.parent().unwrap_or_else(|| Path::new(".")).join("target").join("trace");
    let builder = Runtime::builder()
        .approver(Arc::new(UndeclaredCheckApprover))
        .tracer(Tracer::open(&trace_dir, corvid_driver::fresh_run_id()));
    apply_model_wiring(builder, answers).build()
}

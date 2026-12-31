//! The run receipts of a server `corvid build --target=server` makes
//! (`docs/proposals/run-receipts-on-a-built-server.md`): the generated
//! module, filled from the runtime's own words, and the route it adds.

use corvid_runtime::run_progress::RunState;
use corvid_runtime::{ffi_bridge, kept_answer, run_receipts, streamed_result};

/// The words around the size in `kept_answer::answer_not_kept`, so the
/// generated server says it in the runtime's words.
fn answer_not_kept_parts() -> (String, String) {
    let said = kept_answer::answer_not_kept(0);
    let (before, after) = said.split_once("0.0").expect("the size is said as megabytes with one decimal");
    (before.to_string(), after.to_string())
}

/// The generated module, appended to the server's source.
pub(super) fn render_module() -> String {
    let (before, after) = answer_not_kept_parts();
    let filled = [
        ("__RUN_CHECK_ENV__", format!("{:?}", ffi_bridge::RUN_CHECK_ENV)),
        ("__UNKNOWN_RUN__", format!("{:?}", run_receipts::UNKNOWN_RUN)),
        ("__UNKNOWN_RUN_DETAIL__", format!("{:?}", run_receipts::UNKNOWN_RUN_DETAIL)),
        ("__RETENTION_MS__", run_receipts::FINISHED_RUN_RETENTION_MS.to_string()),
        ("__ANSWER_KEPT_LIMIT_BYTES__", kept_answer::ANSWER_KEPT_LIMIT_BYTES.to_string()),
        ("__ANSWER_NOT_KEPT_BEFORE__", format!("{before:?}")),
        ("__ANSWER_NOT_KEPT_AFTER__", format!("{after:?}")),
        ("__RECEIPT__", format!("{:?}", run_receipts::receipt("__RUN__").to_string())),
        ("__PROGRESS_EVENT__", format!("{:?}", run_receipts::PROGRESS_EVENT)),
        ("__ACCESS_RECHECK_MS__", run_receipts::ACCESS_RECHECK_MS.to_string()),
        ("__CANCEL_LINE__", format!("{:?}", run_receipts::CANCEL_LINE)),
        ("__CANCELLED_STATUS__", run_receipts::CANCELLED_STATUS.to_string()),
        ("__CANCELLED_RESULT__", format!("{:?}", run_receipts::cancelled_result().to_string())),
        ("__RUNNING__", format!("{:?}", RunState::Running.word())),
        ("__SUCCEEDED__", format!("{:?}", RunState::Succeeded.word())),
        ("__RETURNED__", format!("{:?}", RunState::Returned.word())),
        ("__FAILED__", format!("{:?}", RunState::Failed.word())),
        ("__CANCELLED__", format!("{:?}", RunState::Cancelled.word())),
        ("__STREAM_CHUNK__", format!("{:?}", corvid_runtime::route_stream_events::CHUNK)),
        ("__STREAM_COMPLETED__", format!("{:?}", corvid_runtime::route_stream_events::COMPLETED)),
        ("__STREAM_FAILED__", format!("{:?}", corvid_runtime::route_stream_events::FAILED)),
        ("__ITEMS_KEPT_LIMIT_BYTES__", streamed_result::ITEMS_KEPT_LIMIT_BYTES.to_string()),
        ("__ITEMS_NOT_KEPT__", format!("{:?}", streamed_result::ITEMS_NOT_KEPT)),
        ("__STREAM_ENDED_UNSAID__", format!("{:?}", streamed_result::STREAM_ENDED_UNSAID)),
        ("__ENDED_COMPLETED__", format!("{:?}", streamed_result::ENDED_COMPLETED)),
        ("__ENDED_FAILED__", format!("{:?}", streamed_result::ENDED_FAILED)),
    ];
    let mut module = include_str!("run_receipts_template.rs").to_string();
    for (name, value) in filled {
        module = module.replace(name, &value);
    }
    module
}

/// The router's routes for a run: its read, its progress and its cancel.
pub(super) fn routes() -> &'static str {
    "\n        .route(runs::STATUS_PATH, get(runs::status))\n        .route(runs::PROGRESS_PATH, get(runs::progress))\n        .route(runs::CANCEL_PATH, axum::routing::post(runs::cancel))"
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every place the template marks is filled, except the run's own ID,
    /// which the server puts in each receipt.
    #[test]
    fn the_module_leaves_nothing_unfilled() {
        let module = render_module();
        let unfilled: Vec<&str> = module
            .split("__")
            .skip(1)
            .step_by(2)
            .filter(|name| !name.is_empty() && *name != "RUN" && name.chars().all(|c| c.is_ascii_uppercase() || c == '_'))
            .collect();
        assert!(unfilled.is_empty(), "unfilled: {unfilled:?}");
        assert!(module.contains(&format!("const RETENTION_MS: u64 = {};", run_receipts::FINISHED_RUN_RETENTION_MS)));
    }

    /// A built server says a streamed run ended in the runtime's words, and
    /// writes no word of its own for it.
    #[test]
    fn a_streamed_run_ends_in_the_runtimes_words() {
        let module = render_module();
        assert!(module.contains(&format!("const ENDED_COMPLETED: &str = {:?};", streamed_result::ENDED_COMPLETED)));
        assert!(module.contains(&format!("const ENDED_FAILED: &str = {:?};", streamed_result::ENDED_FAILED)));
        let template = include_str!("run_receipts_template.rs");
        assert!(!template.contains("\"completed\"") && !template.contains("\"failed\""), "the template spells an ending word itself");
    }

    /// The words around the size give back the runtime's sentence.
    #[test]
    fn an_answer_not_kept_is_said_in_the_runtimes_words() {
        let (before, after) = answer_not_kept_parts();
        for size in [9 * 1024 * 1024 + 1, 10_590_000, 123_456_789u64] {
            let tenths = size.saturating_mul(10).div_ceil(1024 * 1024);
            assert_eq!(format!("{before}{}.{}{after}", tenths / 10, tenths % 10), kept_answer::answer_not_kept(size));
        }
    }
}

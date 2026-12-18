//! Keeping what an approved request answered, and reading it back for
//! the reviewer or the person who asked. The store is the runtime's
//! (`corvid_runtime::approved_results`); what to keep, and who may read
//! it, is decided here against this server's program.

pub(super) use corvid_runtime::approved_results::{ApprovedResults, Kept};

/// Keep what an approved request answered, and hand the answer back for
/// the reviewer. It is kept as long after the decision as the request was
/// allowed to wait for one: the time the approval's own policy declares.
/// A store that fails is reported and does not fail the approval, which
/// has already run.
pub(super) fn kept(
    state: &super::ServeState,
    record: &corvid_runtime::approval_queue::ApprovalQueueRecord,
    agent: &str,
    answer: serde_json::Value,
) -> serde_json::Value {
    let mut keep = serde_json::Map::new();
    for field in ["result", "result_kind"] {
        if let Some(value) = answer.get(field) {
            keep.insert(field.to_string(), value.clone());
        }
    }
    let waited_for = record.expires_ms.saturating_sub(record.created_ms);
    let until = super::epoch_ms().saturating_add(waited_for);
    if let Err(error) = state.approved_results.keep(&record.id, agent, &serde_json::Value::Object(keep), until) {
        eprintln!("corvid serve: the result of approval `{}` was not kept for its requester: {error}", record.id);
    }
    answer
}

/// Who is reading an approval's result.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Reader {
    /// Holds the permission to decide.
    Reviewer,
    /// Made the request.
    Requester,
}

/// Add what `record`'s request returned to `view`, for `reader`.
///
/// The requester is shown the result only while they may still make the
/// request: the entry point's own rule is checked again, against their
/// roles as they are now. Being let ask is not being let read the answer
/// for ever. A result that is gone, or was too large to keep, is named.
pub(super) fn add_to(
    view: &mut serde_json::Value,
    state: &super::ServeState,
    record: &corvid_runtime::approval_queue::ApprovalQueueRecord,
    reader: Reader,
) {
    match state.approved_results.read(&record.id, super::epoch_ms()) {
        None => {}
        Some(Kept::TooLarge) => view["result_too_large"] = serde_json::json!(true),
        Some(Kept::Gone { kept_until_ms }) => view["result_kept_until_ms"] = serde_json::json!(kept_until_ms),
        Some(Kept::Answer { agent, answer }) => {
            if reader == Reader::Requester {
                if let Some((policy, path)) = super::held_entry_point(state, &agent) {
                    if policy.requires_auth()
                        && super::authorize_stored_actor(state, &record.requester_actor_id, &record.tenant_id, &policy, &path).is_err()
                    {
                        return;
                    }
                }
            }
            if let serde_json::Value::Object(fields) = answer {
                for (name, value) in fields {
                    view[name] = value;
                }
            }
        }
    }
}

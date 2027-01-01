//! An `approve` statement and a `cites ... strictly` check in a built program: each
//! asks the runtime the interpreter asks, so both engines decide alike.

#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

/// Whether `response` cites `context`, as a prompt's `cites <param>
/// strictly` asks. When it does not, the prompt's failure is held where a
/// `try ... else` takes it, and otherwise the program stops.
///
/// # Safety
/// The three strings must be live Corvid strings, borrowed for the call.
#[no_mangle]
pub unsafe extern "C" fn corvid_citation_check(
    prompt_name: CorvidString,
    context: CorvidString,
    response: CorvidString,
) -> bool {
    // SAFETY: the caller promises three live Corvid strings, which it
    // keeps alive for the call.
    let (prompt_name_ref, context_ref, response_ref) =
        unsafe { (borrow_corvid_string(&prompt_name), borrow_corvid_string(&context), borrow_corvid_string(&response)) };
    if crate::citation::citation_verified(context_ref, response_ref) {
        return true;
    }

    // The one wording, shared with the interpreter. An outage of kind
    // `Model`, as on the interpreter: held where a `try ... else` can take
    // it (compiled code then drops the answer and unwinds), and otherwise
    // the program stops here with the prompt's failure line.
    let error = crate::RuntimeError::AnswerNotCited { prompt: prompt_name_ref.to_string() };
    super::outage::fail_error(super::prompt_exports::prompt_failure(prompt_name_ref, &error), &error, prompt_name_ref);
    false
}

/// An `approve` statement: true when the approval passed. One that did
/// not is answered to a served request's caller, held for a library's
/// host, or stops the program with the interpreter's words and the line
/// of the `approve`.
///
/// # Safety
/// `label`, `arg_types` and `by` must be live Corvid strings, borrowed for
/// the call, and `args_ptr` must hold `argc` 8-byte slots, one for each
/// tag in `arg_types`, as `native_trace::decode_trace_values` reads them.
/// `place` is 0 or a record code generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_approve_sync(
    label: CorvidString,
    arg_types: CorvidString,
    argc: i64,
    args_ptr: i64,
    by: CorvidString,
    place: i64,
) -> bool {
    // SAFETY: the caller promises `label` is a live Corvid string.
    let label = unsafe { read_corvid_string(label) };
    // The role its `approve` names with `by`; the empty string names none.
    // SAFETY: the caller promises `by` is a live Corvid string.
    let by = Some(unsafe { read_corvid_string(by) }).filter(|role| !role.is_empty());
    // SAFETY: the caller promises `arg_types` is a live Corvid string.
    let arg_tags = unsafe { borrow_corvid_string(&arg_types) };
    // SAFETY: the caller promises `argc` slots at `args_ptr`, one for each
    // tag.
    let args = unsafe { crate::native_trace::decode_trace_values(arg_tags, argc, args_ptr) };
    let state = bridge();
    let runtime = state.corvid_runtime();
    let label_for_call = label.clone();
    let asked = args.clone();
    // A route runner's request is decided as `corvid serve` decides it: by
    // the queue for a verified caller of an entry behind `@approval`, and
    // refused otherwise. What does not pass is answered there, and ends
    // the run.
    // A held request run again once approved is decided by the one-call
    // approver, which says what it saw after each `approve`.
    let held = super::held_run_exports::granted();
    let runtime = match chosen_for_this_run() {
        Some(approver) => std::sync::Arc::new(runtime.with_approver(approver)),
        None => runtime,
    };
    // The risk the running action's `@approval` declares is shown on the
    // card, through the same scope the interpreter puts it in.
    let risk = super::declared_risk::current();
    let result = super::wait(&state.tokio_handle(), async move {
        crate::approvals::with_declared_risk(risk, runtime.approval_gate_by(&label_for_call, args, by.as_deref())).await
    });
    // A held run that stops at the request's next step, or at a step no
    // reviewer granted, has said so on its grant line, which the runner
    // decides by; nothing failed, so it logs nothing, as `corvid serve`.
    let told = held.as_ref().is_some_and(|granted| granted.next_step().is_some() || granted.not_granted().is_some());
    if held.is_some() {
        super::held_run_exports::tell_grant();
    }
    let result = result.map_err(answered_in_a_request);
    match result {
        Ok(()) => true,
        // Inside a call a library's host made, the refusal is held and the
        // agent unwinds to the host, which reads it as
        // `CORVID_CALL_APPROVAL_REQUIRED`.
        Err(e) if super::library_lock::in_catalog_call() => {
            super::outage::fail_stop(
                format!("corvid: approval `{label}` failed: {e}"),
                super::outage::LibraryStop::ApprovalDenied { label: label.clone(), args: asked },
            );
            false
        }
        Err(e) => {
            stop_if_replay_failed(
                &format!("corvid_approve_sync: approval `{label}` failed"),
                &e,
            );
            if told {
                return false;
            }
            let words = e.to_string();
            // SAFETY: `place` is 0 or a record code generation wrote, as
            // this function requires.
            unsafe { super::stop_place::StopPlace::at(place) }.stop(&words, &words)
        }
    }
}

/// An approval that did not pass in a served request's first run, answered
/// to its caller there: `202` with the request held when it was queued,
/// `403` when refused, and the run ends
/// (`approval_wait_exports::answer`). An `approve` statement and a call
/// that asks for its own approval, such as an untrusted MCP server's, both
/// come here, so the request is answered the same way for either. In a
/// held request's run, or outside a request, `failure` is handed back.
pub(super) fn answered_in_a_request(failure: crate::RuntimeError) -> crate::RuntimeError {
    if super::held_run_exports::granted().is_none() && super::route_runner_exports::serving_a_route() {
        super::approval_wait_exports::answer(failure)
    } else {
        failure
    }
}

/// The approver this run decides every approval by, as `corvid serve`
/// decides a request's: a held run's one-call approver once it is approved;
/// for a route's request, the queue for a verified caller of an entry
/// behind `@approval`, and refusal otherwise
/// (`approval_wait_exports::approver`). A durable job's run refuses every
/// approval, as the interpreter's worker does: a job has no person waiting
/// on it, and the environment the worker passes on cannot say yes for one
/// (`CORVID_APPROVE_AUTO` is not read). `None` for any other run, where the
/// program's own approver decides (the terminal, or
/// `CORVID_APPROVE_AUTO`). An `approve` statement and an approval the
/// runtime asks for itself, such as an untrusted MCP server's call, both
/// come here, so neither can reach the terminal from a served request,
/// whose standard input is the request's body, or from a job.
pub(super) fn chosen_for_this_run() -> Option<std::sync::Arc<dyn crate::approvals::Approver>> {
    if let Some(granted) = super::held_run_exports::granted() {
        return Some(granted);
    }
    if super::route_runner_exports::serving_a_route() {
        return Some(super::approval_wait_exports::approver(super::route_runner_exports::request().label()));
    }
    if running_a_durable_job() {
        return Some(std::sync::Arc::new(crate::approvals::ProgrammaticApprover::always_no()));
    }
    None
}

/// Whether this run is a durable job a worker started (`CORVID_JOB_QUEUE`
/// and `CORVID_JOB_ID`), read from the runtime that run is bound to.
fn running_a_durable_job() -> bool {
    super::state::bridge_if_initialized().is_some_and(|state| state.corvid_runtime().durable_job().is_some())
}

/// The runtime's approver in a built program: [`chosen_for_this_run`] when
/// the run serves a request, else the program's own.
pub(super) struct RunApprover(pub(super) std::sync::Arc<dyn crate::approvals::Approver>);

impl crate::approvals::Approver for RunApprover {
    fn approve<'a>(
        &'a self,
        req: &'a crate::ApprovalRequest,
    ) -> futures::future::BoxFuture<'a, Result<crate::ApprovalDecision, crate::RuntimeError>> {
        Box::pin(async move {
            match chosen_for_this_run() {
                Some(chosen) => chosen.approve(req).await,
                None => self.0.approve(req).await,
            }
        })
    }
}

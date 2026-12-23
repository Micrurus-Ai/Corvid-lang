use super::*;

#[no_mangle]
pub unsafe extern "C" fn corvid_citation_check(
    prompt_name: CorvidString,
    context: CorvidString,
    response: CorvidString,
) -> bool {
    let prompt_name_ref = unsafe { borrow_corvid_string(&prompt_name) };
    let context_ref = unsafe { borrow_corvid_string(&context) };
    let response_ref = unsafe { borrow_corvid_string(&response) };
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

#[no_mangle]
pub unsafe extern "C" fn corvid_approve_sync(
    label: CorvidString,
    arg_types: CorvidString,
    argc: i64,
    args_ptr: i64,
) -> bool {
    let label = unsafe { read_corvid_string(label) };
    let arg_tags = unsafe { borrow_corvid_string(&arg_types) };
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
    let serving = held.is_none() && super::route_runner_exports::serving_a_route();
    let runtime = if let Some(granted) = held.clone() {
        std::sync::Arc::new(runtime.with_approver(granted))
    } else if serving {
        std::sync::Arc::new(runtime.with_approver(super::approval_wait_exports::approver(super::route_runner_exports::request().label())))
    } else {
        runtime
    };
    // The risk the running action's `@approval` declares is shown on the
    // card, through the same scope the interpreter puts it in.
    let risk = super::declared_risk::current();
    let result = super::wait(&state.tokio_handle(), async move {
        crate::approvals::with_declared_risk(risk, runtime.approval_gate(&label_for_call, args)).await
    });
    // A held run that stops at the request's next step, or at a step no
    // reviewer granted, has said so on its grant line, which the runner
    // decides by; nothing failed, so it logs nothing, as `corvid serve`.
    let told = held.as_ref().is_some_and(|granted| granted.next_step().is_some() || granted.not_granted().is_some());
    if held.is_some() {
        super::held_run_exports::tell_grant();
    }
    let result = if serving { result.map_err(super::approval_wait_exports::answer) } else { result };
    match result {
        Ok(()) => true,
        // Inside a call a library's host made, the refusal is held and the
        // agent unwinds to the host, which reads it as
        // `CORVID_CALL_APPROVAL_REQUIRED` (library failures LF-1).
        Err(e) if super::library_lock::in_catalog_call() => {
            super::outage::fail_stop(
                format!("corvid: approval `{label}` failed: {e}"),
                super::outage::LibraryStop::ApprovalDenied { label: label.clone(), args: asked },
            );
            false
        }
        Err(e) => {
            panic_if_replay_runtime_error(
                &format!("corvid_approve_sync: approval `{label}` failed"),
                &e,
            );
            if !told {
                eprintln!("corvid_approve_sync: approval `{label}` failed: {e}");
            }
            false
        }
    }
}

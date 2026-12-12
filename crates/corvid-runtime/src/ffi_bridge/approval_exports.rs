use super::*;

#[no_mangle]
pub unsafe extern "C" fn corvid_citation_verify_or_panic(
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

    // The one wording, shared with the interpreter. Compiled code still
    // stops here: holding this outage for `try ... else` is planned.
    panic!("{}", crate::RuntimeError::AnswerNotCited { prompt: prompt_name_ref.to_string() });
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
    let result = super::wait(&state.tokio_handle(), async move { runtime.approval_gate(&label_for_call, args).await });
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
            eprintln!("corvid_approve_sync: approval `{label}` failed: {e}");
            false
        }
    }
}

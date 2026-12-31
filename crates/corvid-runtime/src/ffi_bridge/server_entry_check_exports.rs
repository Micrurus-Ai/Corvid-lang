//! A built server whose program has no routes and no actions runs its
//! entry program for each request, and asks it what it asks a route
//! runner: whether its stores answer (`/readyz`) and, once at start, for
//! its priced Application Contract. A build for such a server marks the
//! entry program with one call, [`corvid_answer_server_checks`], where it
//! starts and once its runtime is built, so it answers either question
//! and ends, and never runs its entry agent to answer one.

/// Answer the server's question, if it asked one, and end the run.
#[no_mangle]
pub extern "C" fn corvid_answer_server_checks() {
    super::ready_check_exports::answer_for_an_entry_program();
    if std::env::var(super::contract_check_exports::CONTRACT_CHECK_ENV).as_deref() == Ok("1") && super::state::bridge_if_initialized().is_none() {
        // Pricing reads the runtime's prices; a program that asks no model
        // does not build it to run, so it is built to answer.
        if super::state::corvid_runtime_init() != 0 {
            super::process_end::end_process(1);
        }
    }
    super::contract_check_exports::answer_when_asked();
}

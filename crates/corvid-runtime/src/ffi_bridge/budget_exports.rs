//! The run-time `@budget` stop for native code (native parallel arms
//! NP-4a): the interpreter's rule that a budget covers everything its call
//! tree spends, with the same message (`crate::budget`).
//!
//! Native code opens a budget scope around each call to an agent with a
//! `@budget`, and the binary's `main` turns stopping on. Model spend is
//! recorded into every scope open, and the first budget passed, outermost
//! first, stops the program (`observation_handles::record_llm_usage`).

/// Turns on stopping the program when a spend passes a budget. A native
/// binary's `main` calls it; a library does not.
#[no_mangle]
pub extern "C" fn corvid_budget_stops() {
    crate::observation_handles::stop_when_budget_passed();
}

/// Opens the scope of a call to an agent whose `@budget` is `bound`.
#[no_mangle]
pub extern "C" fn corvid_budget_scope_begin(bound: f64) {
    crate::observation_handles::begin_budget_scope(bound);
}

/// Closes the innermost call's budget scope.
#[no_mangle]
pub extern "C" fn corvid_budget_scope_end() {
    crate::observation_handles::end_budget_scope();
}

//! The run-time `@budget` stop for native code (native parallel arms
//! NP-4a): the interpreter's rule that a budget covers everything its call
//! tree spends, with the same message (`crate::budget`).
//!
//! Native code opens a budget scope around each call to an agent with a
//! `@budget`, and the binary's `main` turns stopping on. Model spend is
//! recorded into every scope open, and the first budget passed, outermost
//! first, stops the program (`observation_handles::record_llm_usage`).

#![deny(clippy::undocumented_unsafe_blocks)]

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

/// Opens the scope of a call to an agent whose `@budget` is `bound`, the
/// amount as the compiler wrote it into the binary: exact decimal text,
/// never a float (exact money XM-2). Text that is not an amount can only
/// come from a compiler bug, and it stops the program with that reason;
/// it never becomes $0 or no budget.
///
/// # Safety
/// `bound` must be a live Corvid string, as a compiled literal is.
#[no_mangle]
pub unsafe extern "C" fn corvid_budget_scope_begin_text(bound: crate::abi::CorvidString) {
    // SAFETY: the caller promises `bound` is a live Corvid string.
    crate::observation_handles::begin_budget_scope_exact(unsafe { compiled_amount(&bound) });
}

/// A compiled `@budget`'s text as the exact amount it is.
///
/// # Safety
/// `text` must be a live Corvid string.
pub(crate) unsafe fn compiled_amount(text: &crate::abi::CorvidString) -> corvid_decimal::Decimal {
    // SAFETY: the caller promises `text` is a live Corvid string.
    let text = unsafe { super::borrow_corvid_string(text) };
    corvid_decimal::Decimal::parse(text)
        .unwrap_or_else(|error| panic!("a compiled `@budget` amount `{text}` is not an amount ({error}); this is a compiler bug"))
}

/// Closes the innermost call's budget scope.
#[no_mangle]
pub extern "C" fn corvid_budget_scope_end() {
    crate::observation_handles::end_budget_scope();
}

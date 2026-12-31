//! A record built inside a library call with a value outside its field's
//! `where` refinement.
//!
//! Compiled code checks a refined value and calls a stopping handler here
//! when it breaks its rule: it ends the program through
//! [`super::outage::stop_program`], so a served run's record is ended and
//! charged by the run itself. In a library build, compiled code checks a
//! refined field where a record is built and calls the holding handlers
//! instead. Each holds the failure, with the same message, when the
//! compiled code tests the slot right after the construction, and returns;
//! the half-built record is released as the code unwinds. Anywhere else it
//! calls the stopping handler. Each takes where the value is written (a
//! `StopPlace` record, or 0), so a program run from the command line stops
//! with the interpreter's lines.

#![deny(clippy::undocumented_unsafe_blocks)]

use super::stop_place::StopPlace;
use super::strings::borrow_corvid_string;
use crate::abi::CorvidString;

/// What an `Int`, or a list's count, outside its bounds is told.
fn int_refusal(before: &str, value: i64, after: &str) -> String {
    format!("{before}{value}{after}")
}

/// What a `String` outside its rule is told: the value as JSON text, as
/// the interpreter shows it.
fn text_refusal(before: &str, text: &str, after: &str) -> String {
    format!("{before}{}{after}", serde_json::Value::from(text))
}

/// An `Int` outside its `between` bounds, or a list outside its
/// `len_between` bounds, shown as its count. Stops the program.
///
/// # Safety
/// `message` and `suffix` must be live Corvid strings; `place` is 0 or a
/// record code generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_refinement_violated_int(message: CorvidString, value: i64, suffix: CorvidString, place: i64) {
    // SAFETY: the strings are live Corvid strings, as this function
    // requires.
    let (before, after) = unsafe { (borrow_corvid_string(&message), borrow_corvid_string(&suffix)) };
    // SAFETY: `place` is 0 or a record code generation wrote, as this
    // function requires.
    super::rule_to_ask::stop_on_breach(&int_refusal(before, value, after), unsafe { StopPlace::at(place) })
}

/// A `String` outside its `len_between` bounds, or blank where its rule
/// is `not_blank`. Stops the program.
///
/// # Safety
/// `message`, `value` and `suffix` must be live Corvid strings; `place` is 0 or a
/// record code generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_refinement_violated_text(message: CorvidString, value: CorvidString, suffix: CorvidString, place: i64) {
    // SAFETY: the strings are live Corvid strings, as this function
    // requires.
    let (before, text, after) = unsafe { (borrow_corvid_string(&message), borrow_corvid_string(&value), borrow_corvid_string(&suffix)) };
    // SAFETY: `place` is 0 or a record code generation wrote, as this
    // function requires.
    super::rule_to_ask::stop_on_breach(&text_refusal(before, text, after), unsafe { StopPlace::at(place) })
}

/// An `Int` outside its `between` bounds, or a list outside its
/// `len_between` bounds, shown as its count.
///
/// # Safety
/// `message` and `suffix` must be live Corvid strings; `place` is 0 or a
/// record code generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_refinement_hold_int(message: CorvidString, value: i64, suffix: CorvidString, place: i64) {
    let held = {
        // SAFETY: the strings are live Corvid strings, as this function
        // requires.
        let (before, after) = unsafe { (borrow_corvid_string(&message), borrow_corvid_string(&suffix)) };
        super::outage::hold_runtime_error(&int_refusal(before, value, after))
    };
    if !held {
        // SAFETY: the arguments are as this function requires, which is what
        // the stopping handler requires.
        unsafe { corvid_refinement_violated_int(message, value, suffix, place) }
    }
}

/// A `String` outside its `len_between` bounds, shown as JSON text, as
/// the interpreter shows it.
///
/// # Safety
/// `message`, `value` and `suffix` must be live Corvid strings; `place` is 0 or a
/// record code generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_refinement_hold_text(message: CorvidString, value: CorvidString, suffix: CorvidString, place: i64) {
    let held = {
        // SAFETY: the strings are live Corvid strings, as this function
        // requires.
        let (before, text, after) =
            unsafe { (borrow_corvid_string(&message), borrow_corvid_string(&value), borrow_corvid_string(&suffix)) };
        super::outage::hold_runtime_error(&text_refusal(before, text, after))
    };
    if !held {
        // SAFETY: the arguments are as this function requires, which is what
        // the stopping handler requires.
        unsafe { corvid_refinement_violated_text(message, value, suffix, place) }
    }
}

/// A `Decimal` outside its `between` bounds, shown as its exact text and
/// unquoted, as the interpreter shows a number. Stops the program.
///
/// # Safety
/// `message`, `value` and `suffix` must be live Corvid strings; `place` is 0 or a
/// record code generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_refinement_violated_decimal(message: CorvidString, value: CorvidString, suffix: CorvidString, place: i64) {
    // SAFETY: the strings are live Corvid strings, as this function
    // requires.
    let (before, text, after) = unsafe { (borrow_corvid_string(&message), borrow_corvid_string(&value), borrow_corvid_string(&suffix)) };
    // SAFETY: `place` is 0 or a record code generation wrote, as this
    // function requires.
    super::rule_to_ask::stop_on_breach(&format!("{before}{text}{after}"), unsafe { StopPlace::at(place) })
}

/// [`corvid_refinement_violated_decimal`], held for the host when the code
/// tests the slot after the construction.
///
/// # Safety
/// As for [`corvid_refinement_violated_decimal`].
#[no_mangle]
pub unsafe extern "C" fn corvid_refinement_hold_decimal(message: CorvidString, value: CorvidString, suffix: CorvidString, place: i64) {
    let held = {
        // SAFETY: the strings are live Corvid strings, as this function
        // requires.
        let (before, text, after) =
            unsafe { (borrow_corvid_string(&message), borrow_corvid_string(&value), borrow_corvid_string(&suffix)) };
        super::outage::hold_runtime_error(&format_args!("{before}{text}{after}"))
    };
    if !held {
        // SAFETY: the arguments are as this function requires, which is what
        // the stopping handler requires.
        unsafe { corvid_refinement_violated_decimal(message, value, suffix, place) }
    }
}

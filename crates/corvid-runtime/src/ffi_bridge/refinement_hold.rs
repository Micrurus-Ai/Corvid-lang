//! A record built inside a library call with a value outside its field's
//! `where` refinement (library failures LF-3c).
//!
//! In a library build, compiled code checks a refined field where a record
//! is built and calls these handlers instead of the stopping ones in
//! `runtime/strings.c`. Each holds the failure, with the same message,
//! when the compiled code tests the slot right after the construction, and
//! returns; the half-built record is released as the code unwinds. Anywhere
//! else it calls the stopping handler, so a binary and an unhoisted check
//! print and exit exactly as before.

use super::strings::borrow_corvid_string;
use crate::abi::CorvidString;

extern "C" {
    fn corvid_refinement_violated_int(message: CorvidString, value: i64, suffix: CorvidString);
    fn corvid_refinement_violated_text(message: CorvidString, value: CorvidString, suffix: CorvidString);
}

/// An `Int` outside its `between` bounds, or a list outside its
/// `len_between` bounds, shown as its count.
///
/// # Safety
/// `message` and `suffix` must be live Corvid strings.
#[no_mangle]
pub unsafe extern "C" fn corvid_refinement_hold_int(message: CorvidString, value: i64, suffix: CorvidString) {
    let held = {
        let (before, after) = unsafe { (borrow_corvid_string(&message), borrow_corvid_string(&suffix)) };
        super::outage::hold_runtime_error(&format_args!("{before}{value}{after}"))
    };
    if !held {
        unsafe { corvid_refinement_violated_int(message, value, suffix) }
    }
}

/// A `String` outside its `len_between` bounds, shown as JSON text, as
/// the interpreter shows it.
///
/// # Safety
/// `message`, `value` and `suffix` must be live Corvid strings.
#[no_mangle]
pub unsafe extern "C" fn corvid_refinement_hold_text(message: CorvidString, value: CorvidString, suffix: CorvidString) {
    let held = {
        let (before, text, after) =
            unsafe { (borrow_corvid_string(&message), borrow_corvid_string(&value), borrow_corvid_string(&suffix)) };
        let shown = serde_json::Value::from(text).to_string();
        super::outage::hold_runtime_error(&format_args!("{before}{shown}{after}"))
    };
    if !held {
        unsafe { corvid_refinement_violated_text(message, value, suffix) }
    }
}

/// A `Decimal` outside its `between` bounds, shown as its exact text and
/// unquoted, as the interpreter shows a number. Stops the program.
///
/// # Safety
/// `message`, `value` and `suffix` must be live Corvid strings.
#[no_mangle]
pub unsafe extern "C" fn corvid_refinement_violated_decimal(message: CorvidString, value: CorvidString, suffix: CorvidString) {
    let (before, text, after) = unsafe { (borrow_corvid_string(&message), borrow_corvid_string(&value), borrow_corvid_string(&suffix)) };
    eprintln!("corvid: runtime error: {before}{text}{after}");
    super::process_end::end_process(1);
}

/// [`corvid_refinement_violated_decimal`], held for the host when the code
/// tests the slot after the construction (LF-3c).
///
/// # Safety
/// As for [`corvid_refinement_violated_decimal`].
#[no_mangle]
pub unsafe extern "C" fn corvid_refinement_hold_decimal(message: CorvidString, value: CorvidString, suffix: CorvidString) {
    let held = {
        let (before, text, after) =
            unsafe { (borrow_corvid_string(&message), borrow_corvid_string(&value), borrow_corvid_string(&suffix)) };
        super::outage::hold_runtime_error(&format_args!("{before}{text}{after}"))
    };
    if !held {
        unsafe { corvid_refinement_violated_decimal(message, value, suffix) }
    }
}

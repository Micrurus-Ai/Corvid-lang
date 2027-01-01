//! A native program's command-line arguments, read as the interpreter
//! reads them: by the request-text rule a path segment, a query field and
//! a form field use (`request_text_json`), then decoded into the native
//! value through the parameter's decode plan, and refused in the
//! interpreter's words (`crate::command_line_arguments`).
//!
//! The generated `main` passes a table naming the entry agent, each
//! parameter and its text shape, checks the count once, and reads each
//! argument. Before, native code read only `Int`, `Float`, `Bool` and
//! `String` arguments, with words of its own (readiness 683).

#![deny(clippy::undocumented_unsafe_blocks)]

use crate::abi::CorvidString;
use crate::command_line_arguments::{refused, wrong_count, OPENING, REFUSED_STATUS};
use corvid_public_json::request_text::request_text_json;
use corvid_types::text_parameters::TextShape;
use std::ffi::{c_char, c_void, CStr};

/// The entry agent and its parameters, as code generation writes them.
#[derive(serde::Deserialize)]
struct Arguments {
    agent: String,
    params: Vec<Parameter>,
}

#[derive(serde::Deserialize)]
struct Parameter {
    name: String,
    shape: TextShape,
}

/// The argument table code generation wrote.
///
/// # Safety
/// `table` must be a live Corvid string.
unsafe fn arguments(table: &CorvidString) -> Arguments {
    // SAFETY: the caller promises `table` is a live Corvid string.
    serde_json::from_str(unsafe { table.as_str() }).expect("internal compiler error: the entry's argument table is not readable")
}

fn refuse(sentence: String) -> ! {
    say!("{OPENING}{sentence}");
    super::process_end::end_process(REFUSED_STATUS)
}

/// Stop the program when it was given `given` arguments and its entry
/// agent takes another number.
///
/// # Safety
/// `table` is the argument table code generation wrote.
#[no_mangle]
pub unsafe extern "C" fn corvid_entry_argument_count(table: CorvidString, given: i64) {
    // SAFETY: the caller promises the table code generation wrote.
    let arguments = unsafe { arguments(&table) };
    if given as usize != arguments.params.len() {
        let names: Vec<&str> = arguments.params.iter().map(|param| param.name.as_str()).collect();
        refuse(wrong_count(&arguments.agent, &names, given.max(0) as usize));
    }
}

/// The `index`th argument, `raw`, as the native value of its parameter,
/// or the program stops with the sentence its refusal is told.
///
/// # Safety
/// `table` is the argument table code generation wrote, `raw` a C string,
/// and `plan`, `plan_len` and `typeinfos` describe the parameter's type,
/// as for `corvid_json_decode_typed`.
#[no_mangle]
pub unsafe extern "C" fn corvid_entry_argument(
    table: CorvidString,
    index: i64,
    raw: *const c_char,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
) -> i64 {
    // SAFETY: the caller promises the table code generation wrote.
    let arguments = unsafe { arguments(&table) };
    let param = &arguments.params[index as usize];
    // SAFETY: the caller promises `raw` is a C string, one of the
    // program's arguments, which live as long as it runs.
    let raw = unsafe { CStr::from_ptr(raw) }.to_string_lossy();
    let json = request_text_json(&raw, param.shape).unwrap_or_else(|why| refuse(refused(&arguments.agent, &param.name, &raw, &why)));
    // SAFETY: the caller promises the plan describes the parameter's type.
    unsafe { super::typed_json::native_value_from_json_located(&json, plan, plan_len, typeinfos) }
        .unwrap_or_else(|error| refuse(refused(&arguments.agent, &param.name, &raw, &error.why)))
}

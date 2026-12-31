//! std:json's builder calls from native code: `json_object_new`, the four
//! `json_object_set_*` and `json_object_finish`.
//!
//! Each runs the function the interpreter's tool runs
//! (`crate::json::dispatch_build`). A builder travels as a native object
//! ([`super::json_builder_object`]), never as JSON, so a `json_object_set_*`
//! changes the one builder every name holding it sees, as on the
//! interpreter. Nothing is recorded, as the interpreter records nothing for
//! these pure, in-memory calls.
//! (`docs/proposals/a-built-program-builds-json.md`)

#![allow(unsafe_code)]
#![deny(clippy::undocumented_unsafe_blocks)]

use std::ffi::c_void;

use serde_json::Value as J;

use crate::abi::CorvidString;
use crate::native_layout::RESULT_TAG_OK;

extern "C" {
    fn corvid_retain(payload: *const u8);
}

/// A builder call from native code, with the contract of
/// [`super::db_exports::corvid_db_call`]: `args` are the arguments after
/// the builder, each as public JSON text, `handle` the native builder
/// object (null for `json_object_new`), and the answer is written to
/// `payload`: the builder object, or `json_object_finish`'s text decoded
/// by `plan`.
///
/// # Safety
/// `name` and the `arg_count` texts at `args` must be live Corvid
/// strings, `handle` a live native builder object for any call but
/// `json_object_new`, and the rest as for `corvid_runtime_call`.
#[no_mangle]
pub unsafe extern "C" fn corvid_json_builder_call(
    name: CorvidString,
    args: *const CorvidString,
    arg_count: i64,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
    payload: *mut i64,
    handle: *const c_void,
    reversible: i64,
    place: *const u8,
    place_len: i64,
) -> i64 {
    if super::outage::library_stop_held() {
        // SAFETY: `payload` is a writable, aligned slot, as this function
        // requires (as for `corvid_runtime_call`).
        unsafe { payload.write(0) };
        return RESULT_TAG_OK;
    }
    // SAFETY: `name` is a live Corvid string, as this function requires.
    let name = unsafe { name.as_str() }.to_string();
    if !super::before_tool_call(&name, reversible != 0) {
        // SAFETY: `payload` is a writable, aligned slot, as this function
        // requires (as for `corvid_runtime_call`).
        unsafe { payload.write(0) };
        return RESULT_TAG_OK;
    }
    let values: Vec<J> = (0..arg_count.max(0) as usize)
        .map(|index| {
            // SAFETY: `args` holds `arg_count` live Corvid strings, as this
            // function requires, and `index` is below `arg_count`.
            let text = unsafe { (*args.add(index)).as_str() };
            serde_json::from_str(text).unwrap_or_else(|err| {
                panic!("internal compiler error: native code encoded an argument of `{name}` that is not JSON: {err}")
            })
        })
        .collect();
    // SAFETY: a `handle` that is not null is a live native builder object,
    // as this function requires.
    let given = (!handle.is_null()).then(|| unsafe { super::json_builder_object::json_builder_of(handle) }.clone());
    let built = crate::json::dispatch_build(&name, given.clone(), &values)
        .unwrap_or_else(|| panic!("internal compiler error: `{name}` is not a builder call"));
    match built {
        // `json_object_set_*` answers the builder it was given: the same
        // object, so every name holding it sees the change.
        Ok(crate::json::Built::Builder(builder)) => {
            let object = match given {
                Some(given) if std::sync::Arc::ptr_eq(&given, &builder) => {
                    // SAFETY: `handle` is the live builder object the call was given; the
                    // answer is a new reference to it.
                    unsafe { corvid_retain(handle.cast()) };
                    handle.cast_mut()
                }
                _ => super::json_builder_object::new_json_builder_object(builder),
            };
            // SAFETY: `payload` is a writable, aligned slot, as this function
            // requires (as for `corvid_runtime_call`).
            unsafe { payload.write(object as i64) };
            RESULT_TAG_OK
        }
        Ok(crate::json::Built::Text(text)) => {
            let runtime = super::bridge().corvid_runtime();
            // SAFETY: `place` and `place_len` are static text in the binary, or
            // null, as this function requires (as for `corvid_runtime_call`).
            let place = unsafe { super::outage::static_place(place, place_len) };
            // SAFETY: the plan, its typeinfos and `payload` are as for
            // `corvid_runtime_call`, as this function requires, which is what
            // `write_answer` requires.
            unsafe { super::typed_json::write_answer(&runtime, &name, J::String(text), plan, plan_len, typeinfos, payload, place) }
        }
        // The builder's lock poisoned, which the interpreter reports as a
        // runtime error, and so does a built program.
        Err(err) => {
            // SAFETY: `place` and `place_len` are static text in the binary, or
            // null, as this function requires (as for `corvid_runtime_call`).
            let place = unsafe { super::outage::static_place(place, place_len) };
            super::outage::fail_error_at(format!("corvid: `{name}`: {err}"), &err, &name, place);
            // SAFETY: `payload` is a writable, aligned slot, as this function
            // requires (as for `corvid_runtime_call`).
            unsafe { payload.write(0) };
            RESULT_TAG_OK
        }
    }
}

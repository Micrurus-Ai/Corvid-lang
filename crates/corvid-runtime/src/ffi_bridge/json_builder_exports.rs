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
        unsafe { payload.write(0) };
        return RESULT_TAG_OK;
    }
    let name = unsafe { name.as_str() }.to_string();
    if !super::before_tool_call(&name, reversible != 0) {
        unsafe { payload.write(0) };
        return RESULT_TAG_OK;
    }
    let values: Vec<J> = (0..arg_count.max(0) as usize)
        .map(|index| {
            let text = unsafe { (*args.add(index)).as_str() };
            serde_json::from_str(text).unwrap_or_else(|err| {
                panic!("internal compiler error: native code encoded an argument of `{name}` that is not JSON: {err}")
            })
        })
        .collect();
    let given = (!handle.is_null()).then(|| unsafe { super::json_builder_object::json_builder_of(handle) }.clone());
    let built = crate::json::dispatch_build(&name, given.clone(), &values)
        .unwrap_or_else(|| panic!("internal compiler error: `{name}` is not a builder call"));
    match built {
        // `json_object_set_*` answers the builder it was given: the same
        // object, so every name holding it sees the change.
        Ok(crate::json::Built::Builder(builder)) => {
            let object = match given {
                Some(given) if std::sync::Arc::ptr_eq(&given, &builder) => {
                    unsafe { corvid_retain(handle.cast()) };
                    handle.cast_mut()
                }
                _ => super::json_builder_object::new_json_builder_object(builder),
            };
            unsafe { payload.write(object as i64) };
            RESULT_TAG_OK
        }
        Ok(crate::json::Built::Text(text)) => {
            let runtime = super::bridge().corvid_runtime();
            let place = unsafe { super::outage::static_place(place, place_len) };
            unsafe { super::typed_json::write_answer(&runtime, &name, J::String(text), plan, plan_len, typeinfos, payload, place) }
        }
        // The builder's lock poisoned, which the interpreter reports as a
        // runtime error, and so does a built program.
        Err(err) => {
            let place = unsafe { super::outage::static_place(place, place_len) };
            super::outage::fail_error_at(format!("corvid: `{name}`: {err}"), &err, &name, place);
            unsafe { payload.write(0) };
            RESULT_TAG_OK
        }
    }
}

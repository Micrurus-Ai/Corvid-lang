//! `std:db`'s calls from native code: `db_open`, `db_query`,
//! `db_query_rows` and `db_execute`.
//!
//! Each runs the interpreter's own function (`Runtime::db_open_tool`,
//! `db_query_tool`, `db_query_rows_tool`, `db_execute_tool`), so confinement to `[io] root`,
//! parameter binding, the trace records and replay's quarantine are one
//! implementation. A connection travels as a native handle object
//! ([`super::db_handle_object`]), never as JSON, so no answer and no
//! argument can forge one.
//! (`docs/proposals/a-built-program-opens-its-own-database.md`)

#![allow(unsafe_code)]
#![deny(clippy::undocumented_unsafe_blocks)]

use std::ffi::c_void;

use serde_json::Value as J;

use crate::abi::CorvidString;
use crate::db::DbValue;
use crate::native_layout::RESULT_TAG_OK;

/// Whether native code makes `name`'s call through [`corvid_db_call`]:
/// every `std:db` call, `db_query_rows` included, whose rows come back as
/// native `JsonValue`s ([`super::json_value_object`]).
pub fn is_native_db_tool(name: &str) -> bool {
    matches!(name, "db_open" | "db_query" | "db_query_rows" | "db_execute")
}

/// A `std:db` call from native code, with the contract of
/// [`super::typed_json::corvid_runtime_call`]: `args` are the arguments
/// after the handle, each as public JSON text (`db_open`'s path;
/// `db_query`'s and `db_execute`'s SQL and parameters), `handle` the
/// native handle object (null for `db_open`), and the declared
/// `Result<T, String>` is written to `payload`. A database's failure is the
/// `Err`, in the interpreter's words; a deadline that passes is an outage,
/// as on the interpreter.
///
/// # Safety
/// `name` and the `arg_count` texts at `args` must be live Corvid
/// strings, `handle` a live native handle object for any call but
/// `db_open`, and the rest as for `corvid_runtime_call`.
#[no_mangle]
pub unsafe extern "C" fn corvid_db_call(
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
        // SAFETY: the caller promises `payload` is the result's writable
        // payload slot.
        unsafe { payload.write(0) };
        return RESULT_TAG_OK;
    }
    // SAFETY: the caller promises `name` is a live Corvid string.
    let name = unsafe { name.as_str() }.to_string();
    if !super::before_tool_call(&name, reversible != 0) {
        // SAFETY: the caller promises `payload` is the result's writable
        // payload slot.
        unsafe { payload.write(0) };
        return RESULT_TAG_OK;
    }
    let values: Vec<J> = (0..arg_count.max(0) as usize)
        .map(|index| {
            // SAFETY: `index` is below `arg_count`, and the caller promises
            // that many live Corvid strings at `args`.
            let text = unsafe { (*args.add(index)).as_str() };
            serde_json::from_str(text).unwrap_or_else(|err| {
                panic!("internal compiler error: native code encoded an argument of `{name}` that is not JSON: {err}")
            })
        })
        .collect();
    let text = |index: usize| values.get(index).and_then(J::as_str).unwrap_or_default().to_string();
    let state = super::bridge();
    let runtime = state.corvid_runtime();
    let call_runtime = runtime.clone();
    let call_name = name.clone();
    // SAFETY: for any call but `db_open` the caller promises `handle` is a
    // live native handle object.
    let connection = (name != "db_open").then(|| unsafe { super::db_handle_object::db_handle_of(handle) }.clone());
    // A parameter the database cannot take is the call's `Err`, as on the
    // interpreter, and nothing is sent to the database.
    let params = match DbValue::from_params(values.get(1).and_then(J::as_array).map(Vec::as_slice).unwrap_or_default()) {
        Ok(params) => params,
        Err(why) => {
            // SAFETY: `plan`, `typeinfos`, `payload` and `place` are passed
            // on as the caller handed them, under the same contract.
            return unsafe {
                super::typed_json::write_answer(&runtime, &name, serde_json::json!({ "err": why.to_string() }), plan, plan_len, typeinfos, payload, super::outage::static_place(place, place_len))
            }
        }
    };
    // The database's own failure is an `Answered::Failed`, so only a
    // passed deadline is an `Err` here.
    let answered = super::outage::within_deadline(&state.tokio_handle(), async move {
        Ok(match connection {
            None => match call_runtime.db_open_tool(text(0)).await {
                Ok(opened) => Answered::Opened(opened),
                Err(err) => Answered::Failed(err.to_string()),
            },
            Some(connection) => {
                let reply = if call_name == "db_query" {
                    call_runtime.db_query_tool(&connection, text(0), params).await
                } else if call_name == "db_query_rows" {
                    call_runtime.db_query_rows_tool(&connection, text(0), params).await
                } else {
                    call_runtime.db_execute_tool(&connection, text(0), params).await
                };
                match reply {
                    Ok(json) => Answered::Reply(json),
                    Err(err) => Answered::Failed(err.to_string()),
                }
            }
        })
    });
    match answered {
        // SAFETY: `plan`, `typeinfos`,
        // `payload` and `place` are passed on as the caller handed them, and
        // the new handle object is live, with the one reference the `Ok`
        // takes over.
        Ok(Answered::Opened(opened)) => unsafe {
            super::typed_json::write_ok_object(plan, plan_len, typeinfos, super::db_handle_object::new_db_handle_object(opened), payload)
        },
        // SAFETY: as for the arm above.
        Ok(Answered::Reply(json)) => unsafe {
            super::typed_json::write_answer(&runtime, &name, serde_json::json!({ "ok": json }), plan, plan_len, typeinfos, payload, super::outage::static_place(place, place_len))
        },
        // SAFETY: as for the arm above.
        Ok(Answered::Failed(message)) => unsafe {
            super::typed_json::write_answer(&runtime, &name, serde_json::json!({ "err": message }), plan, plan_len, typeinfos, payload, super::outage::static_place(place, place_len))
        },
        Err(err) => {
            super::stop_if_replay_failed(&format!("corvid: `{name}`"), &err);
            // SAFETY: `place` is the static text code generation embedded.
            let place = unsafe { super::outage::static_place(place, place_len) };
            super::outage::fail_error_at(format!("corvid: `{name}`: {err}"), &err, &name, place);
            // SAFETY: the caller promises `payload` is the result's writable
            // payload slot.
            unsafe { payload.write(0) };
            RESULT_TAG_OK
        }
    }
}

/// What a `std:db` call gave, before it is written as a native value.
enum Answered {
    /// `db_open`'s new connection.
    Opened(std::sync::Arc<crate::db::DbHandleInner>),
    /// A query's or a statement's answer, in its JSON form.
    Reply(J),
    /// The database's failure, in the interpreter's words: the `Err`.
    Failed(String),
}

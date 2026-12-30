//! A `JsonValue` in native code (std:json's reads and `db_query_rows` in a
//! built program).
//!
//! A native `JsonValue` is a reference-counted heap object of the C
//! allocator's `corvid_typeinfo_JsonValue`. Its 8-byte payload holds a
//! pointer to a boxed `Arc<serde_json::Value>`, the value the interpreter
//! holds in `Value::JsonValue`. Compiled code retains, releases and passes
//! the object and never reads it; this module is the only code that opens
//! the box. A value crosses to and from the runtime as the JSON it holds,
//! which is its public JSON form (`corvid-public-json`), so the codec's
//! builder and reader are its only makers and readers besides `==`.
//! (`docs/proposals/a-built-program-reads-untyped-json.md`)

use std::ffi::c_void;
use std::sync::Arc;

extern "C" {
    fn corvid_alloc_typed(payload_bytes: i64, typeinfo: *const c_void) -> *mut u8;
    static corvid_typeinfo_JsonValue: u8;
}

/// A new native `JsonValue` object holding `value`, with one reference.
pub(crate) fn new_json_value_object(value: Arc<serde_json::Value>) -> *mut c_void {
    let boxed = Box::into_raw(Box::new(value));
    let payload = unsafe { corvid_alloc_typed(8, std::ptr::addr_of!(corvid_typeinfo_JsonValue).cast()) };
    unsafe { payload.cast::<*mut Arc<serde_json::Value>>().write(boxed) };
    payload.cast()
}

/// The value a native `JsonValue` object holds.
///
/// # Safety
/// `object` must be a live native `JsonValue` object.
pub(crate) unsafe fn json_value_of<'a>(object: *const c_void) -> &'a Arc<serde_json::Value> {
    let boxed = unsafe { object.cast::<*const Arc<serde_json::Value>>().read() };
    unsafe { &*boxed }
}

/// Drops the boxed value of an object the allocator is freeing.
///
/// # Safety
/// Called once per object, by the allocator, with the object's payload.
#[no_mangle]
pub unsafe extern "C" fn corvid_json_value_drop_payload(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let slot = payload.cast::<*mut Arc<serde_json::Value>>();
    let boxed = unsafe { slot.read() };
    if !boxed.is_null() {
        unsafe { slot.write(std::ptr::null_mut()) };
        drop(unsafe { Box::from_raw(boxed) });
    }
}

/// Two slots holding native `JsonValue` objects, compared as `==` compares
/// them: the structural-equality walker's entry for a `JsonValue` field,
/// item or payload.
///
/// # Safety
/// Both slots must hold live native `JsonValue` objects.
pub(crate) unsafe fn slots_equal(left: u64, right: u64) -> bool {
    unsafe { corvid_json_value_eq(left as *const c_void, right as *const c_void) == 1 }
}

/// `a == b` on two `JsonValue`s: 1 when their JSON is equal, as the
/// interpreter compares them (`**a == **b`), 0 otherwise.
///
/// # Safety
/// Both must be live native `JsonValue` objects.
#[no_mangle]
pub unsafe extern "C" fn corvid_json_value_eq(a: *const c_void, b: *const c_void) -> i64 {
    i64::from(**unsafe { json_value_of(a) } == **unsafe { json_value_of(b) })
}

/// A `JsonValue` as a program's printed result shows it on its own
/// (`crate::json::shown_value`).
///
/// # Safety
/// `value` must be a live native `JsonValue` object.
#[no_mangle]
pub unsafe extern "C" fn corvid_json_value_display(value: *const c_void) -> crate::abi::CorvidString {
    super::strings::string_from_rust(crate::json::shown_value(unsafe { json_value_of(value) }))
}

//! A `JsonBuilder` in native code (std:json's builder in a built program).
//!
//! A native `JsonBuilder` is a reference-counted heap object of the C
//! allocator's `corvid_typeinfo_JsonBuilder`. Its 8-byte payload holds a
//! pointer to a boxed `Arc<Mutex<Map>>`, the builder the interpreter holds
//! in `Value::JsonBuilder`. `json_object_set_*` changes that map in place
//! and answers the same object, so every name that holds the builder sees
//! the change, as on the interpreter. Compiled code retains, releases and
//! passes the object and never reads it; this module is the only code that
//! opens the box. A builder has no JSON form: it crosses to the runtime
//! only as the object itself ([`super::json_builder_exports`]).
//! (`docs/proposals/a-built-program-builds-json.md`)

use std::ffi::c_void;
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value as J};

/// The builder the interpreter and a built program both hold.
pub(crate) type Builder = Arc<Mutex<Map<String, J>>>;

extern "C" {
    fn corvid_alloc_typed(payload_bytes: i64, typeinfo: *const c_void) -> *mut u8;
    static corvid_typeinfo_JsonBuilder: u8;
}

/// A new native `JsonBuilder` object holding `builder`, with one reference.
pub(crate) fn new_json_builder_object(builder: Builder) -> *mut c_void {
    let boxed = Box::into_raw(Box::new(builder));
    let payload = unsafe { corvid_alloc_typed(8, std::ptr::addr_of!(corvid_typeinfo_JsonBuilder).cast()) };
    unsafe { payload.cast::<*mut Builder>().write(boxed) };
    payload.cast()
}

/// The builder a native `JsonBuilder` object holds.
///
/// # Safety
/// `object` must be a live native `JsonBuilder` object.
pub(crate) unsafe fn json_builder_of<'a>(object: *const c_void) -> &'a Builder {
    let boxed = unsafe { object.cast::<*const Builder>().read() };
    unsafe { &*boxed }
}

/// Drops the boxed builder of an object the allocator is freeing.
///
/// # Safety
/// Called once per object, by the allocator, with the object's payload.
#[no_mangle]
pub unsafe extern "C" fn corvid_json_builder_drop_payload(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let slot = payload.cast::<*mut Builder>();
    let boxed = unsafe { slot.read() };
    if !boxed.is_null() {
        unsafe { slot.write(std::ptr::null_mut()) };
        drop(unsafe { Box::from_raw(boxed) });
    }
}

/// Two slots holding native `JsonBuilder` objects, compared as `==`
/// compares them: the structural-equality walker's entry for a
/// `JsonBuilder` field, item or payload.
///
/// # Safety
/// Both slots must hold live native `JsonBuilder` objects.
pub(crate) unsafe fn slots_equal(left: u64, right: u64) -> bool {
    unsafe { corvid_json_builder_eq(left as *const c_void, right as *const c_void) == 1 }
}

/// `a == b` on two `JsonBuilder`s: 1 when they are one builder, as the
/// interpreter compares them (`Arc::ptr_eq`), 0 otherwise.
///
/// # Safety
/// Both must be live native `JsonBuilder` objects.
#[no_mangle]
pub unsafe extern "C" fn corvid_json_builder_eq(a: *const c_void, b: *const c_void) -> i64 {
    i64::from(Arc::ptr_eq(unsafe { json_builder_of(a) }, unsafe { json_builder_of(b) }))
}

/// A `JsonBuilder` as a program's printed result shows it on its own
/// (`crate::json::shown_builder`).
///
/// # Safety
/// `builder` must be a live native `JsonBuilder` object.
#[no_mangle]
pub unsafe extern "C" fn corvid_json_builder_display(builder: *const c_void) -> crate::abi::CorvidString {
    super::strings::string_from_rust(crate::json::shown_builder(unsafe { json_builder_of(builder) }))
}

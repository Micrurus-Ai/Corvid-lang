//! A `DbHandle` in native code (std:db in a built program).
//!
//! A native handle is a reference-counted heap object of the C
//! allocator's `corvid_typeinfo_DbHandle`. Its 8-byte payload holds a
//! pointer to a boxed `Arc<DbHandleInner>`, the connection the
//! interpreter holds in `Value::DbHandle`, so opening, querying,
//! executing, replay's quarantine and `==` are one
//! implementation on both engines. Compiled code retains, releases and
//! passes the object and never reads it; this module is the only code
//! that opens the box. The box is dropped when the allocator frees the
//! object (`corvid_db_handle_drop_payload`), and the connection closes
//! when its last handle goes.
//! (`docs/proposals/a-built-program-opens-its-own-database.md`)

use std::ffi::c_void;
use std::sync::Arc;

use crate::db::DbHandleInner;

extern "C" {
    fn corvid_alloc_typed(payload_bytes: i64, typeinfo: *const c_void) -> *mut u8;
    static corvid_typeinfo_DbHandle: u8;
}

/// A new native handle object holding `handle`, with one reference.
pub(crate) fn new_db_handle_object(handle: Arc<DbHandleInner>) -> *mut c_void {
    let boxed = Box::into_raw(Box::new(handle));
    let payload = unsafe { corvid_alloc_typed(8, std::ptr::addr_of!(corvid_typeinfo_DbHandle).cast()) };
    unsafe { payload.cast::<*mut Arc<DbHandleInner>>().write(boxed) };
    payload.cast()
}

/// The connection a native handle object holds.
///
/// # Safety
/// `object` must be a live native handle object.
pub(crate) unsafe fn db_handle_of<'a>(object: *const c_void) -> &'a Arc<DbHandleInner> {
    let boxed = unsafe { object.cast::<*const Arc<DbHandleInner>>().read() };
    unsafe { &*boxed }
}

/// Drops the boxed connection of an object the allocator is freeing.
///
/// # Safety
/// Called once per object, by the allocator, with the object's payload.
#[no_mangle]
pub unsafe extern "C" fn corvid_db_handle_drop_payload(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let slot = payload.cast::<*mut Arc<DbHandleInner>>();
    let boxed = unsafe { slot.read() };
    if !boxed.is_null() {
        unsafe { slot.write(std::ptr::null_mut()) };
        drop(unsafe { Box::from_raw(boxed) });
    }
}

/// Two slots holding native handle objects, compared as `==` compares
/// them: the structural-equality walker's entry for a `DbHandle` field,
/// item or payload.
///
/// # Safety
/// Both slots must hold live native handle objects.
pub(crate) unsafe fn slots_equal(left: u64, right: u64) -> bool {
    unsafe { corvid_db_handle_eq(left as *const c_void, right as *const c_void) == 1 }
}

/// `a == b` on two handles: 1 when both hold the same connection, as the
/// interpreter compares them (`Arc::ptr_eq`), 0 otherwise.
///
/// # Safety
/// Both must be live native handle objects.
#[no_mangle]
pub unsafe extern "C" fn corvid_db_handle_eq(a: *const c_void, b: *const c_void) -> i64 {
    i64::from(Arc::ptr_eq(unsafe { db_handle_of(a) }, unsafe { db_handle_of(b) }))
}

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

#![deny(clippy::undocumented_unsafe_blocks)]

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
    // SAFETY: the typeinfo is the C allocator's static for this type, and
    // `corvid_alloc_typed` stops the program sooner than answer null.
    let payload = unsafe { corvid_alloc_typed(8, std::ptr::addr_of!(corvid_typeinfo_DbHandle).cast()) };
    // SAFETY: `payload` is the fresh 8-byte, 8-aligned payload just
    // allocated, which no one else holds yet.
    unsafe { payload.cast::<*mut Arc<DbHandleInner>>().write(boxed) };
    payload.cast()
}

/// The connection a native handle object holds.
///
/// # Safety
/// `object` must be a live native handle object.
pub(crate) unsafe fn db_handle_of<'a>(object: *const c_void) -> &'a Arc<DbHandleInner> {
    // SAFETY: the caller promises `object` is a live object of this type,
    // whose payload holds the box's pointer.
    let boxed = unsafe { object.cast::<*const Arc<DbHandleInner>>().read() };
    // SAFETY: the box lives until the allocator frees the object, which
    // the caller's live reference keeps from happening.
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
    // SAFETY: `payload` is non-null and is the payload of the object being
    // freed, whose first 8 bytes hold the box's pointer.
    let boxed = unsafe { slot.read() };
    if !boxed.is_null() {
        // SAFETY: the same slot, cleared so a second call drops nothing.
        unsafe { slot.write(std::ptr::null_mut()) };
        // SAFETY: `boxed` came from `Box::into_raw` when the object was made,
        // and the slot no longer holds it, so it is dropped once.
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
    // SAFETY: the caller promises both slots hold live objects of this type.
    unsafe { corvid_db_handle_eq(left as *const c_void, right as *const c_void) == 1 }
}

/// `a == b` on two handles: 1 when both hold the same connection, as the
/// interpreter compares them (`Arc::ptr_eq`), 0 otherwise.
///
/// # Safety
/// Both must be live native handle objects.
#[no_mangle]
pub unsafe extern "C" fn corvid_db_handle_eq(a: *const c_void, b: *const c_void) -> i64 {
    // SAFETY: the caller promises both are live native handle objects.
    let (a, b) = unsafe { (db_handle_of(a), db_handle_of(b)) };
    i64::from(Arc::ptr_eq(a, b))
}

//! `CorvidString` factories, descriptor reads, and the C-runtime
//! refcount calls bridge code uses to round-trip Rust strings
//! across the ABI.
//!
//! `string_from_rust` / `string_from_static_str` mint Corvid
//! Strings whose bytes are visible to compiled code as
//! refcounted descriptors. `read_corvid_string` and
//! `borrow_corvid_string` pull text back out for Rust-side
//! consumption. `release_string` retires a `+1` refcount, and
//! the two `corvid_*` extern entry points let compiled code
//! convert a Corvid String into a NUL-terminated C string and
//! free the result later.
//!
//! The underlying allocators (`corvid_string_from_bytes`,
//! `corvid_string_from_static_bytes`, `corvid_release`) live in
//! `runtime/strings.c`; the extern block here declares them.
//!
//! Every `unsafe` block here says why it is sound, and the lint below
//! holds that for each new one.
#![deny(clippy::undocumented_unsafe_blocks)]

use std::ffi::{c_char, CString};

use crate::abi::CorvidString;

/// Convert a Corvid-owned `String` descriptor into a NUL-terminated
/// C string.
///
/// Ownership transfer:
/// - input `value` is consumed and released
/// - returned pointer is heap-owned by Corvid and must be freed with
///   `corvid_free_string`
///
/// # Safety
/// `value` must be a live Corvid string the caller owns and gives up.
#[no_mangle]
pub unsafe extern "C" fn corvid_string_into_cstr(value: CorvidString) -> *mut c_char {
    // SAFETY: compiled code hands over `value` as a live string it owns
    // (this function's contract); it is read before it is released.
    let text = unsafe { read_corvid_string(value) };
    // SAFETY: `value` is the caller's to give up, and nothing reads it
    // after this.
    unsafe { release_string(value) };
    CString::new(text)
        .expect("Corvid string contained interior NUL; `extern \"c\"` string returns must be NUL-free")
        .into_raw()
}

/// Free a C string [`corvid_string_into_cstr`] returned.
///
/// # Safety
/// `value` must be null, or a pointer `corvid_string_into_cstr` returned
/// that has not been freed.
#[no_mangle]
pub unsafe extern "C" fn corvid_free_string(value: *const c_char) {
    if value.is_null() {
        return;
    }
    // SAFETY: `value` must have come from `corvid_string_into_cstr`.
    unsafe {
        let _ = CString::from_raw(value as *mut c_char);
    }
}

extern "C" {
    /// Allocate a heap Corvid String from `bytes` + `length`.
    /// Implemented in C (`runtime/strings.c`). Returns a descriptor
    /// pointer with refcount 1.
    fn corvid_string_from_bytes(bytes: *const u8, length: i64) -> *const u8;

    /// Allocate an immortal Corvid String from `bytes` + `length`.
    /// Used for repeated runtime fixture values where per-use release
    /// work is pure overhead.
    fn corvid_string_from_static_bytes(bytes: *const u8, length: i64) -> *const u8;

    /// Decrement a Corvid String's refcount, freeing when it hits 0.
    /// The refcount sentinel `i64::MIN` short-circuits for immortal
    /// `.rodata` literals.
    fn corvid_release(descriptor: *const u8);
}

/// Allocate a Corvid String from a Rust `String`. The returned
/// `CorvidString` has refcount 1 — caller takes ownership.
pub fn string_from_rust(s: String) -> CorvidString {
    string_from_str(&s)
}

pub(crate) fn string_from_str(s: &str) -> CorvidString {
    let bytes = s.as_bytes();
    let ptr = bytes.as_ptr();
    let len = bytes.len() as i64;
    // SAFETY: `corvid_string_from_bytes` reads `len` bytes starting
    // at `ptr`. We hold `s` alive for the duration of the call, so
    // the bytes are valid. The returned descriptor owns its own
    // allocation — caller is free to drop `s` after this returns.
    let descriptor = unsafe { corvid_string_from_bytes(ptr, len) };
    // SAFETY: `CorvidString` is `#[repr(transparent)]` over a
    // descriptor pointer; transmuting from a raw pointer of the same
    // layout is sound.
    unsafe { std::mem::transmute(descriptor) }
}

/// Allocate an immortal Corvid String from a borrowed Rust string.
/// The returned value can be copied and released arbitrarily; the
/// immortal refcount sentinel makes release a no-op.
pub fn string_from_static_str(s: &str) -> CorvidString {
    let bytes = s.as_bytes();
    let ptr = bytes.as_ptr();
    let len = bytes.len() as i64;
    // SAFETY: `corvid_string_from_static_bytes` copies `len` bytes from
    // `ptr` into an allocation of its own while `s` is borrowed here, so
    // the descriptor does not point into `s`.
    let descriptor = unsafe { corvid_string_from_static_bytes(ptr, len) };
    // SAFETY: as in `string_from_str`: `CorvidString` is
    // `#[repr(transparent)]` over a descriptor pointer.
    unsafe { std::mem::transmute(descriptor) }
}

/// Release a `CorvidString`'s refcount. Used by the `FromCorvidAbi`
/// impl on `String` after copying bytes out — paired with the implicit
/// retain the caller's `+0 ABI` contract performed on entry.
///
/// # Safety
///
/// `cs` must come from valid codegen- or runtime-emitted source
/// (i.e. the caller followed the Corvid ABI when passing the value).
pub unsafe fn release_string(cs: CorvidString) {
    // SAFETY: Transmuting a `#[repr(transparent)]` wrapper back to its
    // single field is sound. `corvid_release` expects a descriptor
    // pointer (the type alias for "CorvidString at the ABI") and
    // tolerates null by short-circuiting.
    unsafe {
        let descriptor: *const u8 = std::mem::transmute(cs);
        corvid_release(descriptor);
    }
}

/// Read a `CorvidString` as an owned Rust `String`.
pub(crate) unsafe fn read_corvid_string(cs: CorvidString) -> String {
    use crate::abi::FromCorvidAbi;
    String::from_corvid_abi(cs)
}

/// Borrow a `CorvidString` as UTF-8 for the duration of the call.
pub(crate) unsafe fn borrow_corvid_string<'a>(cs: &'a CorvidString) -> &'a str {
    // SAFETY: the caller keeps `cs` live for `'a` (this function's
    // contract), which is what `as_str` asks.
    unsafe { cs.as_str() }
}

/// # Safety
/// The receiver must remain a live Corvid string for this call.
#[no_mangle]
pub unsafe extern "C" fn corvid_string_to_upper(value: CorvidString) -> CorvidString {
    // SAFETY: compiled code keeps the receiver live for the call.
    string_from_rust(unsafe { value.as_str() }.to_uppercase())
}

/// # Safety
/// The receiver must remain a live Corvid string for this call.
#[no_mangle]
pub unsafe extern "C" fn corvid_string_to_lower(value: CorvidString) -> CorvidString {
    // SAFETY: compiled code keeps the receiver live for the call.
    string_from_rust(unsafe { value.as_str() }.to_lowercase())
}

/// # Safety
/// The receiver must remain a live Corvid string for this call.
#[no_mangle]
pub unsafe extern "C" fn corvid_string_substring(value: CorvidString, start: i64, end: i64) -> CorvidString {
    // SAFETY: compiled code keeps the receiver live for the call.
    let piece = crate::string::substring(unsafe { value.as_str() }, start, end);
    string_from_str(piece)
}

/// # Safety
/// Each input descriptor must remain live for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn corvid_string_trim(value: CorvidString) -> CorvidString {
    // SAFETY: compiled code keeps the receiver live for the call.
    string_from_str(unsafe { value.as_str() }.trim())
}

/// # Safety
/// Each input descriptor must remain live for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn corvid_string_contains(value: CorvidString, needle: CorvidString) -> u8 {
    // SAFETY: compiled code keeps each string live for the call.
    unsafe { value.as_str().contains(needle.as_str()) as u8 }
}

/// # Safety
/// Each input descriptor must remain live for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn corvid_string_starts_with(value: CorvidString, prefix: CorvidString) -> u8 {
    // SAFETY: compiled code keeps each string live for the call.
    unsafe { value.as_str().starts_with(prefix.as_str()) as u8 }
}

/// # Safety
/// Each input descriptor must remain live for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn corvid_string_ends_with(value: CorvidString, suffix: CorvidString) -> u8 {
    // SAFETY: compiled code keeps each string live for the call.
    unsafe { value.as_str().ends_with(suffix.as_str()) as u8 }
}

/// # Safety
/// Each input descriptor must remain live for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn corvid_string_replace(value: CorvidString, from: CorvidString, to: CorvidString) -> CorvidString {
    // SAFETY: compiled code keeps each string live for the call.
    string_from_rust(unsafe { value.as_str().replace(from.as_str(), to.as_str()) })
}

/// # Safety
/// The inputs must remain live. The destination must be a fresh native list of strings.
#[no_mangle]
pub unsafe extern "C" fn corvid_string_split(value: CorvidString, separator: CorvidString, list: *mut std::ffi::c_void) -> *mut std::ffi::c_void {
    extern "C" {
        fn corvid_list_append(list: *mut std::ffi::c_void, slot: i64);
    }
    // SAFETY: compiled code keeps each string live for the call.
    let separator = unsafe { separator.as_str() };
    if separator.is_empty() {
        // Inside a library the failure returns to the host, and the empty
        // list is released when the code after the call unwinds (LF-3c).
        // The interpreter's sentence, from the one place it is written.
        if super::outage::hold_runtime_error(&crate::string::EMPTY_SEPARATOR) {
            return list;
        }
        // SAFETY: `list` is the fresh list compiled code handed over
        // (this function's contract); it is released once, here, and not
        // returned.
        unsafe { corvid_release(list.cast()) };
        super::native_scalar::runtime_trap(&crate::string::EMPTY_SEPARATOR)
    }
    // SAFETY: compiled code keeps `value` live for the call.
    for piece in unsafe { value.as_str() }.split(separator) {
        // SAFETY: `piece` borrows `value`, live for the call; the bytes
        // are copied into a string of its own.
        let descriptor = unsafe { corvid_string_from_bytes(piece.as_ptr(), piece.len() as i64) };
        // SAFETY: `list` is a live list of strings (this function's
        // contract), and the new string's one reference moves into it.
        unsafe { corvid_list_append(list, descriptor as isize as i64) };
    }
    list
}

/// `list.join(separator)` for a list of strings: the pieces in order with
/// the separator between them, as the interpreter writes it.
///
/// # Safety
/// `list` must be a live native list of strings and `separator` a live
/// string; both are borrowed for the call.
#[no_mangle]
pub unsafe extern "C" fn corvid_list_join_strings(list: u64, separator: CorvidString) -> CorvidString {
    extern "C" {
        fn corvid_list_slots(payload: u64) -> *const u64;
    }
    // SAFETY: `list` is a live native list (this function's contract);
    // both list layouts begin with the length (`runtime/list_layout.h`).
    let length = unsafe { *(list as *const i64) }.max(0) as usize;
    // SAFETY: as above; `corvid_list_slots` reads the list's own layout.
    let slots = unsafe { corvid_list_slots(list) };
    let pieces: Vec<&str> = (0..length)
        // SAFETY: each of the `length` slots holds a live string the list
        // owns, and the list is live for the call.
        .map(|index| unsafe { borrow_corvid_string(&*slots.add(index).cast::<CorvidString>()) })
        .collect();
    // SAFETY: compiled code keeps `separator` live for the call.
    string_from_rust(pieces.join(unsafe { separator.as_str() }))
}

/// Borrow a String and initialize a Result<Int, String> payload slot.
/// Return 0 for Ok or 1 for Err, transferring the error string to the caller.
///
/// # Safety
/// The input descriptor must remain live for this call. `payload` must
/// point to an aligned, writable native Result payload slot.
#[no_mangle]
pub unsafe extern "C" fn corvid_string_parse_int(value: CorvidString, payload: *mut i64) -> i64 {
    // SAFETY: compiled code keeps `value` live for the call.
    let text = unsafe { borrow_corvid_string(&value) };
    match crate::string::parse_int(text) {
        Ok(number) => {
            // SAFETY: `payload` is an aligned, writable result slot (this
            // function's contract).
            unsafe { payload.write(number) };
            0
        }
        Err(message) => {
            // SAFETY: as above; the slot holds a string on the `Err` side,
            // and the new string's one reference moves into it.
            unsafe { payload.cast::<CorvidString>().write(string_from_rust(message)) };
            1
        }
    }
}

/// Borrow a String and initialize a Result<Float, String> payload slot,
/// as [`corvid_string_parse_int`] does for an Int.
///
/// # Safety
/// The input descriptor must remain live for this call. `payload` must
/// point to an aligned, writable native Result payload slot.
#[no_mangle]
pub unsafe extern "C" fn corvid_string_parse_float(value: CorvidString, payload: *mut f64) -> i64 {
    // SAFETY: compiled code keeps `value` live for the call.
    let text = unsafe { borrow_corvid_string(&value) };
    match crate::string::parse_float(text) {
        Ok(number) => {
            // SAFETY: `payload` is an aligned, writable result slot (this
            // function's contract).
            unsafe { payload.write(number) };
            0
        }
        Err(message) => {
            // SAFETY: as above; the slot holds a string on the `Err` side,
            // and the new string's one reference moves into it.
            unsafe { payload.cast::<CorvidString>().write(string_from_rust(message)) };
            1
        }
    }
}

#[cfg(test)]
mod wiping_tests {
    use super::*;

    extern "C" {
        fn corvid_retain(payload: *const u8);
    }

    #[test]
    fn only_a_sole_heap_string_is_wiped() {
        // SAFETY: every string here is made in the block and released no
        // more often than it is held: the shared one is retained once and
        // released twice, the immortal one is never freed.
        unsafe {
            let sole = string_from_str("sk_live_123");
            assert!(sole.wipe_if_sole_owner());
            assert!(sole.as_str().bytes().all(|b| b == 0), "the text is zeros");
            release_string(sole);

            let shared = string_from_str("sk_live_456");
            corvid_retain(std::mem::transmute::<CorvidString, *const u8>(shared));
            assert!(!shared.wipe_if_sole_owner(), "another holder still reads it");
            assert_eq!(shared.as_str(), "sk_live_456");
            release_string(shared);
            release_string(shared);

            let immortal = string_from_static_str("sk_live_789");
            assert!(!immortal.wipe_if_sole_owner(), "an immortal string may be read-only");
            assert_eq!(immortal.as_str(), "sk_live_789");
        }
    }
}

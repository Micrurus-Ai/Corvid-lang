//! A `Secret` in native code.
//!
//! A native secret is a reference-counted heap object of the C
//! allocator's `corvid_typeinfo_Secret`. Its 8-byte payload holds a
//! pointer to a boxed [`corvid_crypto::Secret`], the value the
//! interpreter holds, so comparison, HMAC keys, password checks and key
//! decoding are one implementation on both tiers. Compiled code retains,
//! releases and passes the object and never reads it; this module is the
//! only code that opens the box. The box is dropped when the allocator
//! frees the object (`corvid_secret_drop_payload`).

#![deny(clippy::undocumented_unsafe_blocks)]

use std::ffi::c_void;

use corvid_crypto::Secret;

extern "C" {
    fn corvid_alloc_typed(payload_bytes: i64, typeinfo: *const c_void) -> *mut u8;
    static corvid_typeinfo_Secret: u8;
}

/// A new native secret object holding `secret`, with one reference.
pub(crate) fn new_secret_object(secret: Secret) -> *mut c_void {
    let boxed = Box::into_raw(Box::new(secret));
    // SAFETY: `corvid_typeinfo_Secret` is a static the C runtime defines, so taking its
    // address is sound; `corvid_alloc_typed` takes the 8-byte payload size and that typeinfo,
    // and returns a live payload or ends the process, never null.
    let payload = unsafe { corvid_alloc_typed(8, std::ptr::addr_of!(corvid_typeinfo_Secret).cast()) };
    // SAFETY: `payload` is a fresh 8-byte, 8-aligned payload no one else holds yet, so
    // writing the box pointer into it is in bounds; the object now owns the box, dropped by
    // `corvid_secret_drop_payload` when the allocator frees it.
    unsafe { payload.cast::<*mut Secret>().write(boxed) };
    payload.cast()
}

/// The secret a native secret object holds.
///
/// # Safety
/// `object` must be a live native secret object, and stay live for as
/// long as the returned reference is used.
pub(crate) unsafe fn secret_of<'a>(object: *const c_void) -> &'a Secret {
    // SAFETY: `object` is a live native secret (this function's contract), whose payload is
    // the 8-byte box pointer `new_secret_object` wrote.
    let boxed = unsafe { object.cast::<*const Secret>().read() };
    // SAFETY: the box stays allocated until the allocator frees the object, so the reference
    // is valid while the caller keeps `object` live, which `'a` must not outlast.
    unsafe { &*boxed }
}

/// Drops the boxed secret of an object the allocator is freeing.
///
/// # Safety
/// Called once per object, by the allocator, with the object's payload.
#[no_mangle]
pub unsafe extern "C" fn corvid_secret_drop_payload(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let slot = payload.cast::<*mut Secret>();
    // SAFETY: the allocator passes a non-null payload of a native secret object (this
    // function's contract), whose first 8 bytes are the box pointer.
    let boxed = unsafe { slot.read() };
    if !boxed.is_null() {
        // SAFETY: the same payload slot as just read; clearing it means a second call
        // finds null and drops nothing.
        unsafe { slot.write(std::ptr::null_mut()) };
        // SAFETY: `boxed` came from `Box::into_raw` in `new_secret_object` and the slot that
        // held it is now cleared, so this is the box's only drop.
        drop(unsafe { Box::from_raw(boxed) });
    }
}

/// Two slots holding native secret objects, compared as `==` compares
/// them: the structural-equality walker's entry for a `Secret` field,
/// item or payload.
///
/// # Safety
/// Both slots must hold live native secret objects.
pub(crate) unsafe fn slots_equal(left: u64, right: u64) -> bool {
    // SAFETY: both slots hold live native secret objects, as this function's `# Safety`
    // requires, which is what `corvid_secret_eq` asks.
    unsafe { corvid_secret_eq(left as *const c_void, right as *const c_void) == 1 }
}

/// `a == b` on two secrets: 1 when equal, 0 otherwise, compared in
/// constant time by [`Secret::constant_time_eq`], as the interpreter
/// compares them.
///
/// # Safety
/// Both must be live native secret objects.
#[no_mangle]
pub unsafe extern "C" fn corvid_secret_eq(a: *const c_void, b: *const c_void) -> i64 {
    // SAFETY: `a` and `b` are live native secrets, as this function's `# Safety` requires, and
    // both references end with the comparison.
    i64::from(unsafe { secret_of(a) }.constant_time_eq(unsafe { secret_of(b) }))
}

/// `message.hmac_sha256(key)` and `hmac_sha512` keyed by a secret: the
/// tag of a native `Bytes` message, keyed with the secret's bytes inside
/// `corvid-crypto`, as the interpreter keys it.
macro_rules! secret_hmac {
    ($symbol:ident, $mac:ident) => {
        #[doc = concat!("`message.", stringify!($mac), "(key)` with a `Secret` key.")]
        ///
        /// # Safety
        /// `message` must be a live native Bytes string and `key` a live
        /// native secret object.
        #[no_mangle]
        pub unsafe extern "C" fn $symbol(message: crate::abi::CorvidString, key: *const c_void) -> crate::abi::CorvidString {
            // SAFETY: `message` is a live native Bytes string, as this function's `# Safety`
            // requires; `bytes_of` decodes it into bytes of its own.
            let message = unsafe { super::bytes::bytes_of(&message) };
            // SAFETY: `key` is a live native secret, as this function's `# Safety` requires,
            // and the reference ends when the tag is made.
            let tag = corvid_crypto::$mac(&message, corvid_crypto::HmacKey::Secret(unsafe { secret_of(key) }));
            super::bytes::text_of(&tag)
        }
    };
}

secret_hmac!(corvid_secret_hmac_sha256, hmac_sha256);
secret_hmac!(corvid_secret_hmac_sha512, hmac_sha512);

/// `password.verify_password(hash)`: 1 or 0, by [`Secret::verify_password`].
///
/// # Safety
/// `secret` must be a live native secret object and `hash` a live
/// Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_secret_verify_password(secret: *const c_void, hash: crate::abi::CorvidString) -> i64 {
    // SAFETY: `hash` is a live Corvid string, as this function's `# Safety` requires, and it
    // is borrowed only for this call.
    let hash = unsafe { super::strings::borrow_corvid_string(&hash) };
    // SAFETY: `secret` is a live native secret, as this function's `# Safety` requires, and
    // the reference ends with the check.
    i64::from(unsafe { secret_of(secret) }.verify_password(hash))
}

/// `secret.decode_base64_after(prefix)` into a native
/// `Result<Secret, String>` payload: a new secret object, or the
/// message, which never quotes the secret. Returns the tag.
///
/// # Safety
/// `secret` must be a live native secret object, `prefix` a live Corvid
/// string, and `payload` a writable native Result payload slot.
#[no_mangle]
pub unsafe extern "C" fn corvid_secret_decode_base64_after(
    secret: *const c_void,
    prefix: crate::abi::CorvidString,
    payload: *mut i64,
) -> i64 {
    // SAFETY: `prefix` is a live Corvid string, as this function's `# Safety` requires, and it
    // is borrowed only for this call.
    let prefix = unsafe { super::strings::borrow_corvid_string(&prefix) };
    // SAFETY: `secret` is a live native secret, as this function's `# Safety` requires, and
    // the reference ends with the decode.
    match unsafe { secret_of(secret) }.decode_base64_after(prefix) {
        Ok(key) => {
            // SAFETY: `payload` is a writable native Result payload slot (this function's
            // contract); the new secret's one reference moves into it.
            unsafe { payload.write(new_secret_object(key) as i64) };
            crate::native_layout::RESULT_TAG_OK
        }
        Err(message) => {
            let message = super::strings::string_from_rust(message);
            // SAFETY: `payload` is a writable native Result payload slot (this function's
            // contract), a word wide, which is what a `CorvidString` is; the message's one
            // reference moves into it.
            unsafe { payload.cast::<crate::abi::CorvidString>().write(message) };
            crate::native_layout::RESULT_TAG_ERR
        }
    }
}

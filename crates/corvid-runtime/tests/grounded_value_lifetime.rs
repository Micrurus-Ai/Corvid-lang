//! The sources of a grounded record are forgotten when the record is
//! freed, so a later value at the same address never reads them.
//!
//! Runs in a dedicated process because the native heap is global.
use corvid_runtime::catalog_c_api::corvid_grounded_attest_struct;
use corvid_runtime::ffi_bridge::{release_string, string_from_rust};
use corvid_runtime::grounded_handles::attestation_for_pointer;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Layout mirror of the C `corvid_typeinfo` struct.
#[repr(C)]
struct CorvidTypeinfo {
    size: u32,
    flags: u32,
    destroy_fn: Option<unsafe extern "C" fn(*mut u8)>,
    trace_fn: Option<unsafe extern "C" fn(*mut u8, Option<unsafe extern "C" fn(*mut u8, *mut u8)>, *mut u8)>,
    weak_fn: Option<unsafe extern "C" fn(*mut u8)>,
    elem_typeinfo: *const CorvidTypeinfo,
    name: *const u8,
}

// SAFETY: the statics below hold only function pointers and a literal.
unsafe impl Sync for CorvidTypeinfo {}

extern "C" {
    fn corvid_alloc_typed(payload_bytes: i64, typeinfo: *const CorvidTypeinfo) -> *mut u8;
    fn corvid_retain(payload: *mut u8);
    fn corvid_release(payload: *mut u8);
    fn corvid_gc_from_roots(roots: *mut *mut u8, count: usize);
    fn corvid_live_object_count() -> i64;
}

static OWN_CLEANUPS: AtomicUsize = AtomicUsize::new(0);

/// The record type's own cleanup, which must still run for a tracked value.
unsafe extern "C" fn count_own_cleanup(_payload: *mut u8) {
    OWN_CLEANUPS.fetch_add(1, Ordering::SeqCst);
}

static RECORD: CorvidTypeinfo = CorvidTypeinfo {
    size: 16,
    flags: 0,
    destroy_fn: None,
    trace_fn: None,
    weak_fn: Some(count_own_cleanup),
    elem_typeinfo: std::ptr::null(),
    name: b"Record\0".as_ptr(),
};

static PLAIN_RECORD: CorvidTypeinfo = CorvidTypeinfo {
    size: 16,
    flags: 0,
    destroy_fn: None,
    trace_fn: None,
    weak_fn: None,
    elem_typeinfo: std::ptr::null(),
    name: b"PlainRecord\0".as_ptr(),
};

#[test]
fn a_freed_grounded_record_forgets_its_sources() {
    unsafe {
        let baseline = corvid_live_object_count();
        let source = string_from_rust("catalog".into());
        let attested = |typeinfo: &'static CorvidTypeinfo| {
            let record = corvid_alloc_typed(16, typeinfo);
            corvid_grounded_attest_struct(record as i64, source, 0.9);
            assert_eq!(attestation_for_pointer(record as usize).expect("attested").source_names(), vec!["catalog"]);
            record
        };

        // Final release forgets the sources and still runs the type's own
        // cleanup, once.
        let released = attested(&RECORD);
        corvid_release(released);
        assert!(attestation_for_pointer(released as usize).is_none(), "final release forgets the sources");
        assert_eq!(OWN_CLEANUPS.load(Ordering::SeqCst), 1);

        // A record that is still referenced keeps them; the last release
        // forgets them. A second value of the type shares the first's
        // tracking.
        let shared = attested(&RECORD);
        corvid_retain(shared);
        corvid_release(shared);
        assert!(attestation_for_pointer(shared as usize).is_some(), "a live record keeps its sources");
        corvid_release(shared);
        assert!(attestation_for_pointer(shared as usize).is_none());
        assert_eq!(OWN_CLEANUPS.load(Ordering::SeqCst), 2);

        // A type with no cleanup of its own is tracked too.
        let plain = attested(&PLAIN_RECORD);
        corvid_release(plain);
        assert!(attestation_for_pointer(plain as usize).is_none());

        // A collector sweep forgets them as a final release does. Nothing
        // is rooted, so the source name is released first.
        let swept = attested(&RECORD);
        release_string(source);
        corvid_gc_from_roots(std::ptr::null_mut(), 0);
        assert!(attestation_for_pointer(swept as usize).is_none(), "a sweep forgets the sources");
        assert_eq!(OWN_CLEANUPS.load(Ordering::SeqCst), 3);

        // Whatever is allocated next, at any of those addresses, has no
        // sources until it is given its own.
        let next = corvid_alloc_typed(16, &RECORD);
        assert!(attestation_for_pointer(next as usize).is_none(), "a new value reads no old sources");
        corvid_release(next);
        assert_eq!(corvid_live_object_count(), baseline);
    }
}

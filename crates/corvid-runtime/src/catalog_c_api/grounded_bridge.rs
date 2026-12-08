//! Grounded and observation C bridge exports.

use crate::abi::CorvidString;
use crate::catalog::CorvidCallStatus;
use crate::ffi_bridge::read_corvid_string;
use crate::grounded_handles;
use crate::observation_handles;
use std::cell::RefCell;
use std::ffi::{c_char, CStr, CString};
use std::ptr;

thread_local! {
    static TRANSIENT_STRINGS: RefCell<Vec<CString>> = RefCell::new(Vec::new());
}

pub(super) fn reset_transients() {
    TRANSIENT_STRINGS.with(|arena| arena.borrow_mut().clear());
}

pub(super) fn stash_transient(text: &str) -> *const c_char {
    if text.is_empty() {
        return ptr::null();
    }
    TRANSIENT_STRINGS.with(|arena| {
        let mut arena = arena.borrow_mut();
        let c = CString::new(text).expect("transient text contained NUL");
        let ptr = c.as_ptr();
        arena.push(c);
        ptr
    })
}

pub(super) unsafe fn read_c_string(ptr: *const c_char) -> Result<String, CorvidCallStatus> {
    if ptr.is_null() {
        return Err(CorvidCallStatus::BadArgs);
    }
    CStr::from_ptr(ptr)
        .to_str()
        .map(|value| value.to_owned())
        .map_err(|_| CorvidCallStatus::BadArgs)
}

fn grounded_source_pointers(handle: u64) -> Option<Vec<*const c_char>> {
    let sources = grounded_handles::sources_for_handle(handle)?;
    reset_transients();
    Some(
        sources
            .into_iter()
            .map(|source| stash_transient(&source))
            .collect(),
    )
}

#[no_mangle]
pub unsafe extern "C" fn corvid_grounded_sources(
    handle: u64,
    out: *mut *const c_char,
    capacity: usize,
) -> i32 {
    let Some(sources) = grounded_source_pointers(handle) else {
        return -1;
    };
    if !out.is_null() {
        let count = sources.len().min(capacity);
        ptr::copy_nonoverlapping(sources.as_ptr(), out, count);
    }
    sources.len() as i32
}

/// The confidence a native grounded value carries, read from its
/// attestation, which is keyed by the value itself (a grounded number's or
/// record's pointer, a string's descriptor); 1.0 for a value with none, as
/// the interpreter counts a plain value. A progressive prompt's stages
/// compare their answer's confidence capped by its grounded arguments' own,
/// as the interpreter's `composed_confidence` caps it (native prompt
/// clauses NC-7).
#[no_mangle]
pub extern "C" fn corvid_grounded_value_confidence(value: i64) -> f64 {
    grounded_handles::attestation_for_pointer(value as usize).map_or(1.0, |attestation| attestation.confidence)
}

#[no_mangle]
pub extern "C" fn corvid_grounded_confidence(handle: u64) -> f64 {
    grounded_handles::confidence_for_handle(handle).unwrap_or(f64::NAN)
}

#[no_mangle]
pub extern "C" fn corvid_grounded_release(handle: u64) {
    let released = grounded_handles::release_handle(handle);
    if cfg!(debug_assertions) && handle != grounded_handles::NULL_GROUNDED_HANDLE && !released {
        eprintln!("warning: grounded handle {handle} was already released or never existed");
    }
}

#[no_mangle]
pub extern "C" fn corvid_observation_cost_usd(handle: u64) -> f64 {
    observation_handles::cost_usd_for_handle(handle).unwrap_or(f64::NAN)
}

#[no_mangle]
pub extern "C" fn corvid_observation_latency_ms(handle: u64) -> u64 {
    observation_handles::latency_ms_for_handle(handle).unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn corvid_observation_tokens_in(handle: u64) -> u64 {
    observation_handles::tokens_in_for_handle(handle).unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn corvid_observation_tokens_out(handle: u64) -> u64 {
    observation_handles::tokens_out_for_handle(handle).unwrap_or(0)
}

#[no_mangle]
pub extern "C" fn corvid_observation_exceeded_bound(handle: u64) -> bool {
    observation_handles::exceeded_bound_for_handle(handle).unwrap_or(false)
}

#[no_mangle]
pub extern "C" fn corvid_observation_release(handle: u64) {
    let released = observation_handles::release_handle(handle);
    if cfg!(debug_assertions) && handle != observation_handles::NULL_OBSERVATION_HANDLE && !released
    {
        eprintln!("warning: observation handle {handle} was already released or never existed");
    }
}

/// [`corvid_begin_direct_observation`] for an agent with a `@budget`, the
/// bound as the exact decimal text the compiler wrote (exact money XM-2).
///
/// # Safety
/// `declared_bound` must be a live Corvid string, as a compiled literal is.
#[no_mangle]
pub unsafe extern "C" fn corvid_begin_direct_observation_text(declared_bound: crate::abi::CorvidString) {
    let bound = unsafe { crate::ffi_bridge::budget_exports::compiled_amount(&declared_bound) };
    observation_handles::begin_direct_observation_exact(Some(bound));
}

#[no_mangle]
pub extern "C" fn corvid_begin_direct_observation(declared_bound_usd: f64) {
    let declared_bound = if declared_bound_usd.is_finite() {
        Some(declared_bound_usd)
    } else {
        None
    };
    observation_handles::begin_direct_observation(declared_bound);
}

#[no_mangle]
pub unsafe extern "C" fn corvid_finish_direct_observation(out_handle: *mut u64) {
    if out_handle.is_null() {
        let _ = observation_handles::finish_direct_observation();
        return;
    }
    *out_handle = observation_handles::finish_direct_observation();
}

#[no_mangle]
pub unsafe extern "C" fn corvid_grounded_attest_int(
    value: i64,
    source_name: CorvidString,
    confidence: f64,
) -> i64 {
    let source = read_corvid_string(source_name);
    let chain =
        crate::provenance::ProvenanceChain::with_retrieval(&source, crate::tracing::now_ms());
    new_grounded_number(value, grounded_handles::make_attestation(chain, confidence))
}

#[no_mangle]
pub unsafe extern "C" fn corvid_grounded_attest_float(
    value: f64,
    source_name: CorvidString,
    confidence: f64,
) -> i64 {
    let source = read_corvid_string(source_name);
    let chain =
        crate::provenance::ProvenanceChain::with_retrieval(&source, crate::tracing::now_ms());
    new_grounded_number(value.to_bits() as i64, grounded_handles::make_attestation(chain, confidence))
}

#[no_mangle]
pub unsafe extern "C" fn corvid_grounded_attest_bool(
    value: bool,
    source_name: CorvidString,
    confidence: f64,
) -> i64 {
    let source = read_corvid_string(source_name);
    let chain =
        crate::provenance::ProvenanceChain::with_retrieval(&source, crate::tracing::now_ms());
    new_grounded_number(i64::from(value), grounded_handles::make_attestation(chain, confidence))
}

extern "C" {
    fn corvid_init_grounded_cleanup(forget: extern "C" fn(*mut std::ffi::c_void));
    fn corvid_string_concat(left: CorvidString, right: CorvidString) -> CorvidString;
    fn corvid_track_grounded_value(value: *mut std::ffi::c_void);
    fn corvid_alloc_typed(payload_bytes: i64, typeinfo: *const std::ffi::c_void) -> *mut u8;
    #[cfg(test)]
    fn corvid_release(payload: *const u8);
    static corvid_typeinfo_GroundedNumber: u8;
}

extern "C" fn forget_grounded_pointer(payload: *mut std::ffi::c_void) {
    grounded_handles::forget_pointer_attestation(payload as usize);
}

/// Give the allocator the callback that forgets a freed value's sources,
/// before the first grounded string or number that needs it exists.
fn install_grounded_cleanup() {
    static INSTALL: std::sync::Once = std::sync::Once::new();
    // SAFETY: the callback is a plain function that lives for the program.
    INSTALL.call_once(|| unsafe { corvid_init_grounded_cleanup(forget_grounded_pointer) });
}

/// A grounded number or boolean (grounded methods GM-4a): a new heap value
/// with one reference, whose 8-byte payload holds `bits` (an `Int`, a
/// `Float`'s bits, or 0 or 1 for a `Bool`), and whose sources are
/// `attestation`, keyed by its pointer as a grounded string's are. The
/// allocator forgets them when it frees the value. Compiled code reads the
/// payload directly.
fn new_grounded_number(bits: i64, attestation: std::sync::Arc<grounded_handles::GroundedAttestation>) -> i64 {
    install_grounded_cleanup();
    // SAFETY: the allocator returns a live 8-byte payload of this type.
    let payload = unsafe { corvid_alloc_typed(8, std::ptr::addr_of!(corvid_typeinfo_GroundedNumber).cast()) };
    unsafe { payload.cast::<i64>().write(bits) };
    grounded_handles::attach_pointer_attestation(payload as usize, attestation);
    payload as i64
}

#[no_mangle]
pub unsafe extern "C" fn corvid_grounded_attest_string(
    value: CorvidString,
    source_name: CorvidString,
    confidence: f64,
) -> CorvidString {
    let source = read_corvid_string(source_name);
    let chain =
        crate::provenance::ProvenanceChain::with_retrieval(&source, crate::tracing::now_ms());
    attach_string_attestation(value, grounded_handles::make_attestation(chain, confidence));
    value
}

unsafe fn attach_string_attestation(
    value: CorvidString,
    attestation: std::sync::Arc<grounded_handles::GroundedAttestation>,
) {
    attach_heap_attestation(value.descriptor_key(), attestation);
}

/// Give the heap value at `pointer` (a string descriptor, a record, a
/// list) its sources, keyed by its address, and have the allocator forget
/// them when it frees the value, so a later value at the same address
/// never reads them. A null pointer is left alone.
///
/// # Safety
/// `pointer` must be null or a live value of the native heap.
unsafe fn attach_heap_attestation(pointer: usize, attestation: std::sync::Arc<grounded_handles::GroundedAttestation>) {
    install_grounded_cleanup();
    corvid_track_grounded_value(pointer as *mut std::ffi::c_void);
    grounded_handles::attach_pointer_attestation(pointer, attestation);
}

/// Join two borrowed strings. Bit 0 identifies a grounded left operand and
/// bit 1 a grounded right operand. Success returns an owned descriptor.
/// Invalid flags or a missing required attestation return a null descriptor.
///
/// # Safety
/// Both arguments must be live native string descriptors.
#[no_mangle]
pub unsafe extern "C" fn corvid_grounded_string_concat(
    left: CorvidString,
    right: CorvidString,
    grounded_mask: u8,
) -> CorvidString {
    if !(1..=3).contains(&grounded_mask) {
        return CorvidString::null();
    }
    let Some(attestation) = grounded_handles::derive_string_add(
        (grounded_mask & 1 != 0).then_some(left.descriptor_key()),
        (grounded_mask & 2 != 0).then_some(right.descriptor_key()),
    ) else {
        return CorvidString::null();
    };
    let value = corvid_string_concat(left, right);
    attach_string_attestation(value, attestation);
    value
}

/// Attach a `Grounded<Struct>` attestation by the struct's heap
/// pointer. Mirrors `corvid_grounded_attest_string` — a struct
/// allocation has a stable heap pointer that serves as the key in
/// the same `pointer_attestations` map used for string descriptors.
///
/// The codegen-cl prompt-bridge call site (in
/// `crate::lowering::prompt::emit_grounded_prompt_attestation`)
/// invokes this after `corvid_prompt_call_struct` returns the
/// decoded struct pointer, so the attestation is in place before
/// the value flows into the agent body. The agent's later
/// `unwrap g` reads the underlying pointer; any cdylib export
/// path that wants to surface the handle to a non-Corvid host
/// reaches it via `corvid_grounded_capture_struct_handle` (added
/// alongside).
///
/// `value` is `i64` rather than a typed struct ABI because the
/// Cranelift codegen treats every refcounted heap type as a raw
/// pointer at the C-ABI boundary.
#[no_mangle]
pub unsafe extern "C" fn corvid_grounded_attest_struct(
    value: i64,
    source_name: CorvidString,
    confidence: f64,
) -> i64 {
    let source = read_corvid_string(source_name);
    let chain =
        crate::provenance::ProvenanceChain::with_retrieval(&source, crate::tracing::now_ms());
    attach_heap_attestation(value as usize, grounded_handles::make_attestation(chain, confidence));
    value
}

/// What `corvid_grounded_sources_attach` attests: a number or boolean,
/// passed as its bits and answered as a new grounded number; a heap object
/// keyed by its pointer; or a string descriptor.
pub const GROUNDED_FIELD_NUMBER: i64 = 0;
pub const GROUNDED_FIELD_POINTER: i64 = 1;
pub const GROUNDED_FIELD_STRING: i64 = 2;

/// Start gathering the sources of a value grounded by other values: the
/// result of a builtin method called on a grounded value or given a
/// grounded argument (grounded methods GM-2), a field read from a grounded
/// record, which carries the record's sources (grounded reads GR-1), and
/// the result of an operator with a grounded operand (GM-4a).
#[no_mangle]
pub extern "C" fn corvid_grounded_sources_begin() {
    grounded_handles::begin_gathering_sources();
}

/// Add the sources of the grounded heap value at `operand` (a string
/// descriptor or another heap object). One without an attestation, or
/// zero for a plain operand, adds an empty chain and keeps its place.
#[no_mangle]
pub extern "C" fn corvid_grounded_sources_add(operand: i64) {
    grounded_handles::gather_sources_of(operand as usize);
}

/// Turn the sources gathered so far into what the result of the operator
/// named `op` carries: one derived entry holding each operand's chain in
/// order, as the interpreter records it. Called after every operand was
/// added and before `corvid_grounded_sources_attach`.
///
/// # Safety
/// `op` must be a live native string.
#[no_mangle]
pub unsafe extern "C" fn corvid_grounded_sources_derive(op: CorvidString) {
    grounded_handles::derive_gathered_sources(&read_corvid_string(op));
}

/// Attach the gathered sources, merged, to `value`: by pointer for a heap
/// object (`GROUNDED_FIELD_POINTER`) or a string (`GROUNDED_FIELD_STRING`),
/// which is answered unchanged. A number or boolean
/// (`GROUNDED_FIELD_NUMBER`) is passed as its bits and answered as a new
/// grounded number carrying the sources, with one reference.
///
/// # Safety
/// For `GROUNDED_FIELD_STRING`, `value` must be a live native string
/// descriptor.
#[no_mangle]
pub unsafe extern "C" fn corvid_grounded_sources_attach(value: i64, kind: i64) -> i64 {
    let attestation = grounded_handles::gathered_sources();
    match kind {
        GROUNDED_FIELD_NUMBER => return new_grounded_number(value, attestation),
        GROUNDED_FIELD_STRING => {
            // The codegen passes the string's descriptor word.
            attach_string_attestation(CorvidString::from_descriptor_word(value as usize), attestation);
        }
        GROUNDED_FIELD_POINTER => attach_heap_attestation(value as usize, attestation),
        other => {
            // Codegen takes the codes from this module; any other is a
            // compiler bug, never a number to guess at.
            eprintln!("corvid: internal compiler error: grounded sources attached with unknown kind {other}");
            std::process::abort()
        }
    }
    value
}

#[no_mangle]
pub unsafe extern "C" fn corvid_grounded_capture_string_handle(value: CorvidString) -> u64 {
    grounded_handles::register_handle_for_pointer(value.descriptor_key())
}

/// Promote a heap value's pointer-keyed attestation into the numeric
/// handle store: a record's, or a grounded number's (GM-4a), which is how
/// a library hands its host that number's own sources. Mirrors
/// `corvid_grounded_capture_string_handle` — same map, same lookup, just
/// keyed on the raw pointer rather than a string descriptor pointer.
#[no_mangle]
pub extern "C" fn corvid_grounded_capture_struct_handle(value: i64) -> u64 {
    grounded_handles::register_handle_for_pointer(value as usize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grounded_handles::{attach_pointer_attestation, make_attestation, register_handle_for_pointer, release_handle};
    use crate::provenance::ProvenanceChain;

    /// GM-2: a value grounded by several others carries every source once,
    /// in the order gathered, at the least confidence; a gathering started
    /// inside another does not disturb it.
    #[test]
    fn gathered_sources_merge_in_order_and_nest() {
        use crate::grounded_handles::attestation_for_pointer;
        let source = |name: &str, confidence: f64| make_attestation(ProvenanceChain::with_retrieval(name, 1), confidence);
        attach_pointer_attestation(0x1000, source("catalog", 0.9));
        attach_pointer_attestation(0x2000, source("inventory", 0.6));
        corvid_grounded_sources_begin();
        corvid_grounded_sources_add(0x1000);
        // A call made meanwhile gathers its own.
        corvid_grounded_sources_begin();
        corvid_grounded_sources_add(0x2000);
        // Each result is a grounded number, a real heap value: a value
        // given sources is tracked by the allocator, so it must be one.
        // SAFETY: a number-kind attach reads no pointer.
        let inner = unsafe { corvid_grounded_sources_attach(3, GROUNDED_FIELD_NUMBER) } as usize;
        corvid_grounded_sources_add(0x2000);
        corvid_grounded_sources_add(0x4000); // no attestation: an empty chain
        let outer = unsafe { corvid_grounded_sources_attach(5, GROUNDED_FIELD_NUMBER) } as usize;
        assert_eq!(attestation_for_pointer(inner).expect("the inner value is attested").source_names(), vec!["inventory"]);
        let attested = attestation_for_pointer(outer).expect("the outer value is attested");
        assert_eq!(attested.source_names(), vec!["catalog", "inventory"]);
        assert!((attested.confidence - 0.6).abs() < 1e-9, "the least confidence: {}", attested.confidence);
        // One source, as a field read gathers it.
        corvid_grounded_sources_begin();
        corvid_grounded_sources_add(0x1000);
        let field = unsafe { corvid_grounded_sources_attach(6, GROUNDED_FIELD_NUMBER) } as usize;
        assert_eq!(attestation_for_pointer(field).unwrap().source_names(), vec!["catalog"]);
        // SAFETY: each is a live grounded number holding the bits given.
        unsafe {
            assert_eq!((outer as *const i64).read(), 5);
            for number in [inner, outer, field] {
                corvid_release(number as *const u8);
                assert!(attestation_for_pointer(number).is_none(), "a freed value's sources are forgotten");
            }
        }
    }

    /// GM-4a: an operator's result records the operator and each operand's
    /// chain in order, a plain operand's being empty, exactly as the
    /// interpreter's `ProvenanceChain::derived` does.
    #[test]
    fn an_operator_result_is_derived_from_its_operands_in_order() {
        use crate::grounded_handles::attestation_for_pointer;
        let source = |name: &str, confidence: f64| make_attestation(ProvenanceChain::with_retrieval(name, 1), confidence);
        attach_pointer_attestation(0x8000, source("catalog", 0.9));
        attach_pointer_attestation(0x9000, source("inventory", 0.6));
        corvid_grounded_sources_begin();
        corvid_grounded_sources_add(0x8000);
        corvid_grounded_sources_add(0); // a plain operand
        corvid_grounded_sources_add(0x9000);
        crate::grounded_handles::derive_gathered_sources("add");
        // SAFETY: a number-kind attach reads no pointer.
        let sum = unsafe { corvid_grounded_sources_attach(7, GROUNDED_FIELD_NUMBER) } as usize;
        let attested = attestation_for_pointer(sum).expect("the result is attested");
        let expected = ProvenanceChain::derived(
            "add",
            vec![ProvenanceChain::with_retrieval("catalog", 1), ProvenanceChain::new(), ProvenanceChain::with_retrieval("inventory", 1)],
            0,
        );
        assert_eq!(*attested.provenance, expected);
        assert_eq!(attested.source_names(), vec!["catalog", "inventory"]);
        assert!((attested.confidence - 0.6).abs() < 1e-9);
        // SAFETY: a live grounded number.
        unsafe { corvid_release(sum as *const u8) };
    }

    #[test]
    fn derived_handle_reports_nested_retrievals_in_operand_order() {
        let first = ProvenanceChain::with_retrieval("catalog", 1);
        let mut second = ProvenanceChain::with_retrieval("inventory", 2);
        second.add_prompt_transform("summarize", 3);
        let nested = ProvenanceChain::derived("add", vec![first.clone(), second], 0);
        let chain = ProvenanceChain::derived("add", vec![ProvenanceChain::new(), nested, first], 0);
        assert!(chain.has_retrieval());
        assert!(chain.has_source("inventory"));
        assert!(!chain.has_source("absent"));
        attach_pointer_attestation(0x7000, make_attestation(chain, 0.75));
        let handle = register_handle_for_pointer(0x7000);
        let mut names = [std::ptr::null(); 2];
        // SAFETY: the output array has room for both pointers, which the bridge
        // keeps valid until the next transient-string call on this thread.
        unsafe {
            assert_eq!(
                corvid_grounded_sources(handle, names.as_mut_ptr(), names.len()),
                2
            );
            assert_eq!(
                names.map(|name| CStr::from_ptr(name).to_bytes()),
                [b"catalog".as_slice(), b"inventory"]
            );
        }
        assert!(release_handle(handle));
    }
}

//! The one archive every native Corvid build links.
//!
//! It holds `corvid-runtime`, which generated code calls for tools,
//! approvals, models and tracing, and `corvid-vm`, the interpreter that
//! decides an approver a host loads from source
//! (`docs/proposals/one-approver-evaluator.md`). The runtime cannot hold
//! the interpreter itself, because the interpreter depends on it, so this
//! crate above both builds the archive.
//!
//! An executable never calls into the interpreter, so the linker removes
//! it and the executable does not grow.

pub use corvid_runtime;
pub use corvid_vm;

/// The features this crate is compiled with, as `cargo build --features`
/// takes them: the model engines the archive holds. The code generator
/// rebuilds a stale archive with exactly these, so the rebuilt archive's
/// stamp, which covers them, is the one this crate's stamp names.
pub const ENGINE_FEATURES: &[&str] = &[
    #[cfg(feature = "local-models")]
    "corvid-native-runtime/local-models",
    #[cfg(feature = "onnxruntime")]
    "corvid-native-runtime/onnxruntime",
    #[cfg(feature = "metal")]
    "corvid-native-runtime/metal",
    #[cfg(feature = "llama-cpp")]
    "corvid-native-runtime/llama-cpp",
];

/// The stamp of the runtime and interpreter sources this archive holds
/// (`corvid-source-stamp`). The archive exports `RUNTIME_STAMP_SYMBOL`; a
/// native build checks the archive it links for it, so it never links a
/// runtime other than the one its code was generated for.
// Exporting the stamp needs `no_mangle`, which counts as unsafe code: the
// name is unique to these sources, so no other library defines it.
#[allow(unsafe_code)]
pub mod runtime_stamp {
    include!(concat!(env!("OUT_DIR"), "/runtime_stamp.rs"));
}

/// Load an approver from source, `corvid_register_approver_from_source` in
/// the C header. It installs the interpreter first, so the approver runs on
/// the evaluator every Corvid program runs on. The symbol lives here rather
/// than in the runtime so that only a library, which exports it, links the
/// interpreter; an executable never references it.
///
/// # Safety
/// `source_path` is a NUL-terminated string, and `out_error_message` is
/// null or points to writable storage for one pointer.
#[no_mangle]
#[allow(unsafe_code)]
pub unsafe extern "C" fn corvid_register_approver_from_source(
    source_path: *const std::ffi::c_char,
    max_budget_usd_per_call: f64,
    out_error_message: *mut *mut std::ffi::c_char,
) -> corvid_runtime::approver_bridge::CorvidApproverLoadStatus {
    corvid_vm::approver_engine::install();
    corvid_runtime::catalog_c_api::register_approver_from_source_c(source_path, max_budget_usd_per_call, out_error_message)
}

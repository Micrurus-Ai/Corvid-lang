//! Cranelift `ObjectModule` setup for the host target.
//!
//! AOT-first: we produce a relocatable object file (`.o` on Unix,
//! `.obj` on Windows) and hand it to the system linker. JIT is not on
//! the current native path.

use crate::errors::CodegenError;
use cranelift_codegen::isa::{self, CallConv};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_object::{ObjectBuilder, ObjectModule};

/// Construct an `ObjectModule` targeting the host triple with sensible
/// defaults: PIC, opt-level "speed", no verifier surprises.
pub fn make_host_object_module(module_name: &str) -> Result<ObjectModule, CodegenError> {
    refuse_unsupported_host(&target_lexicon::Triple::host())?;
    let mut flag_builder = settings::builder();
    // Position-independent code — required by Mach-O and by most modern
    // Linux distros for executables.
    flag_builder
        .set("is_pic", "true")
        .map_err(|e| CodegenError::cranelift(format!("settings is_pic: {e}"), span()))?;
    flag_builder
        .set("opt_level", "speed")
        .map_err(|e| CodegenError::cranelift(format!("settings opt_level: {e}"), span()))?;
    // Keep the verifier on — we're in scaffolding; failing loud beats
    // shipping broken machine code.
    flag_builder
        .set("enable_verifier", "true")
        .map_err(|e| CodegenError::cranelift(format!("settings enable_verifier: {e}"), span()))?;
    // Preserve frame pointers so the cycle collector's stack walk can
    // follow RBP without needing
    // OS-specific unwind info (.pdata on Windows, .eh_frame on
    // Linux/macOS). Every refcounted-value-holding frame ends up
    // in the RBP chain, and for each frame we look up its return
    // PC in `corvid_stack_maps` (17c) to find live GC roots.
    //
    // Cost: ~1-2% runtime overhead from reserving RBP as the frame
    // pointer (Cranelift otherwise uses it as GPR). Acceptable
    // given the alternative (emitting + registering OS unwind info
    // at every function define) is a large scope expansion. A
    // future performance work can revisit once measurements warrant it.
    flag_builder
        .set("preserve_frame_pointers", "true")
        .map_err(|e| {
            CodegenError::cranelift(
                format!("settings preserve_frame_pointers: {e}"),
                span(),
            )
        })?;

    let flags = settings::Flags::new(flag_builder);
    let isa_builder = isa::lookup(target_lexicon::Triple::host())
        .map_err(|e| CodegenError::cranelift(format!("isa lookup: {e}"), span()))?;
    let isa = isa_builder
        .finish(flags)
        .map_err(|e| CodegenError::cranelift(format!("isa finish: {e}"), span()))?;

    let default_call_conv: CallConv = isa.default_call_conv();
    let _ = default_call_conv; // accessed via Signature construction later

    let builder = ObjectBuilder::new(
        isa,
        module_name.to_string(),
        cranelift_module::default_libcall_names(),
    )
    .map_err(|e| CodegenError::cranelift(format!("object builder: {e}"), span()))?;
    Ok(ObjectModule::new(builder))
}

/// Refuses a host whose object format Cranelift cannot write yet, by name,
/// before any code is generated. Windows on Arm: Cranelift's COFF writer
/// has no AArch64 GOT relocations (`Aarch64AdrGotPage21`), and building
/// there used to panic inside `cranelift-object`. Widening this is on the
/// roadmap; until then the interpreter runs the program.
pub fn refuse_unsupported_host(host: &target_lexicon::Triple) -> Result<(), CodegenError> {
    use target_lexicon::{Architecture, OperatingSystem};
    if matches!(host.architecture, Architecture::Aarch64(_))
        && host.operating_system == OperatingSystem::Windows
    {
        return Err(CodegenError::not_supported(
            "native builds on Windows on Arm are not supported yet: the code generator cannot \
             write Arm code into a Windows object file. `corvid run` runs the program with the \
             interpreter, and native builds work on Windows x64, macOS and Linux",
            span(),
        ));
    }
    Ok(())
}

/// Why native code cannot be built on this machine at all, or `None`.
/// `corvid run` reads this to choose the interpreter before trying.
pub fn host_native_refusal() -> Option<String> {
    refuse_unsupported_host(&target_lexicon::Triple::host())
        .err()
        .map(|error| match error.kind {
            crate::errors::CodegenErrorKind::NotSupported(reason) => reason,
            other => format!("{other:?}"),
        })
}

fn span() -> corvid_ast::Span {
    corvid_ast::Span::new(0, 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn windows_on_arm_is_refused_by_name_and_other_hosts_are_not() {
        let arm_windows = target_lexicon::Triple::from_str("aarch64-pc-windows-msvc").unwrap();
        let error = refuse_unsupported_host(&arm_windows).unwrap_err().to_string();
        assert!(error.contains("native builds on Windows on Arm are not supported yet"), "{error}");
        assert!(error.contains("`corvid run` runs the program with the interpreter"), "{error}");
        for host in [
            "x86_64-pc-windows-msvc",
            "aarch64-apple-darwin",
            "x86_64-unknown-linux-gnu",
            "aarch64-unknown-linux-gnu",
        ] {
            let triple = target_lexicon::Triple::from_str(host).unwrap();
            assert!(refuse_unsupported_host(&triple).is_ok(), "{host}");
        }
    }
}

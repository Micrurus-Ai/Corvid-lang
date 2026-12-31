//! The mark a build for tests puts in what it makes.
//!
//! A test switch (`corvid_runtime::test_switches`) is honoured only by a
//! run made for tests. A built program, library or runner tells its
//! runtime so with one call, `corvid_built_for_tests(quiet)`, made where
//! it starts and before its runtime is built: in every compiled `main`,
//! and in a library's `corvid_library_declare`. A plain build makes no
//! call, so what it makes honours no switch, whatever its environment
//! sets. The mark is in the code, not beside it, so no file an operator
//! edits can give a plain build one.

use super::*;

/// What a build was made for, and whether its start line is said.
#[derive(Debug, Clone, Copy)]
pub struct BuildMark {
    /// `corvid_built_for_tests(quiet)`.
    pub func: FuncId,
    /// `Some(quiet)` in a build for tests: whether the runtime keeps the
    /// line that says which switches are on to itself, as a runner whose
    /// parent says it does. `None` in a plain build.
    pub for_tests: Option<bool>,
    /// `corvid_built_with_settings(sha256)`.
    pub settings_func: FuncId,
    /// The `corvid.toml` the build put beside what it makes.
    pub settings: crate::CarriedSettings,
    /// `corvid_answer_server_checks()`, called by a built server's entry
    /// program; `None` in every other build.
    pub server_checks: Option<FuncId>,
}

/// Declare `corvid_built_for_tests(quiet)`.
pub(crate) fn declare_build_mark(module: &mut ObjectModule) -> Result<FuncId, CodegenError> {
    let mut signature = module.make_signature();
    signature.params.push(AbiParam::new(I64));
    module
        .declare_function("corvid_built_for_tests", Linkage::Import, &signature)
        .map_err(|e| CodegenError::cranelift(format!("declare corvid_built_for_tests: {e}"), Span::new(0, 0)))
}

/// Declare `corvid_built_with_settings(sha256)`.
pub(crate) fn declare_settings_mark(module: &mut ObjectModule) -> Result<FuncId, CodegenError> {
    let mut signature = module.make_signature();
    signature.params.push(AbiParam::new(I64));
    module
        .declare_function("corvid_built_with_settings", Linkage::Import, &signature)
        .map_err(|e| CodegenError::cranelift(format!("declare corvid_built_with_settings: {e}"), Span::new(0, 0)))
}

/// Declare `corvid_answer_server_checks()`.
pub(crate) fn declare_server_checks(module: &mut ObjectModule) -> Result<FuncId, CodegenError> {
    let signature = module.make_signature();
    module
        .declare_function("corvid_answer_server_checks", Linkage::Import, &signature)
        .map_err(|e| CodegenError::cranelift(format!("declare corvid_answer_server_checks: {e}"), Span::new(0, 0)))
}

/// Answer a built server's ready or contract check, when it asked one,
/// in the entry program of a server with no routes and no actions, once
/// its runtime is built and before its arguments are read or its entry
/// agent runs. Every other build emits nothing.
pub(super) fn emit_server_checks(builder: &mut FunctionBuilder, module: &mut ObjectModule, runtime: &RuntimeFuncs) {
    let Some(func) = runtime.build_mark.server_checks else { return };
    let answer = module.declare_func_in_func(func, builder.func);
    builder.ins().call(answer, &[]);
}

/// Say which `corvid.toml` the build put beside what it makes, where it
/// starts and before its runtime is built, so a file another build put
/// there is not taken for it.
pub(super) fn emit_settings_mark(builder: &mut FunctionBuilder, module: &mut ObjectModule, runtime: &RuntimeFuncs, span: Span) -> Result<(), CodegenError> {
    let Some(settings) = runtime.build_mark.settings.recorded() else { return Ok(()) };
    let text = super::prompt::emit_string_const(builder, module, runtime, &settings, span)?;
    let mark = module.declare_func_in_func(runtime.build_mark.settings_func, builder.func);
    builder.ins().call(mark, &[text]);
    Ok(())
}

/// Say the build was made for tests, where a build for tests starts. A
/// plain build emits nothing.
pub(super) fn emit_build_mark(builder: &mut FunctionBuilder, module: &mut ObjectModule, runtime: &RuntimeFuncs) {
    let Some(quiet) = runtime.build_mark.for_tests else { return };
    let mark = module.declare_func_in_func(runtime.build_mark.func, builder.func);
    let quiet = builder.ins().iconst(I64, i64::from(quiet));
    builder.ins().call(mark, &[quiet]);
}

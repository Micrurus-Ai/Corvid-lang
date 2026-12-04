//! The scope around a call to an agent with a `@budget` (native parallel
//! arms NP-4a). Everything the call spends is held to its budget and to
//! every budget open around it, by the runtime's `budget_exports`; the scope
//! closes when the call returns, which it does on every path, an unwinding
//! outage included.

use super::*;

/// Opens the budget scope of a call to an agent whose budget is `bound`,
/// passed as its exact decimal text, a string literal in the binary's
/// read-only data (exact money XM-2).
pub fn emit_budget_scope_begin(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    bound: corvid_decimal::Decimal,
    span: Span,
) -> Result<(), CodegenError> {
    let begin = module.declare_func_in_func(runtime.budget_scope_begin, builder.func);
    let bound = crate::lowering::prompt::emit_string_const(builder, module, runtime, &bound.canonical_text(), span)?;
    builder.ins().call(begin, &[bound]);
    Ok(())
}

/// Closes the innermost call's budget scope.
pub fn emit_budget_scope_end(builder: &mut FunctionBuilder, module: &mut ObjectModule, runtime: &RuntimeFuncs) {
    let end = module.declare_func_in_func(runtime.budget_scope_end, builder.func);
    builder.ins().call(end, &[]);
}

//! The code that counts a calc rule's rounds and nested calls, emitted where
//! `crate::rule_rounds` says a function counts them. Each piece tests the
//! runtime's one word first, so code that runs outside every rule calls
//! nothing.

use super::*;

/// One round, where a rule is running.
pub(super) fn emit_round(builder: &mut FunctionBuilder, module: &mut ObjectModule, runtime: &RuntimeFuncs) {
    emit_when_a_rule_runs(builder, module, runtime, runtime.rules.round);
}

/// A call to a calc begins, where a rule is running.
pub(super) fn emit_call_enter(builder: &mut FunctionBuilder, module: &mut ObjectModule, runtime: &RuntimeFuncs) {
    emit_when_a_rule_runs(builder, module, runtime, runtime.rules.call_enter);
}

/// A call to a calc returned, where a rule is running.
pub(super) fn emit_call_leave(builder: &mut FunctionBuilder, module: &mut ObjectModule, runtime: &RuntimeFuncs) {
    emit_when_a_rule_runs(builder, module, runtime, runtime.rules.call_leave);
}

/// Call `function`, which takes nothing, when any rule is running.
fn emit_when_a_rule_runs(builder: &mut FunctionBuilder, module: &mut ObjectModule, runtime: &RuntimeFuncs, function: FuncId) {
    let active = module.declare_data_in_func(runtime.rules.active, builder.func);
    let address = builder.ins().symbol_value(I64, active);
    let running = builder.ins().load(I64, MemFlags::trusted(), address, 0);
    let count = builder.create_block();
    let after = builder.create_block();
    builder.ins().brif(running, count, &[], after, &[]);
    builder.switch_to_block(count);
    builder.seal_block(count);
    let function = module.declare_func_in_func(function, builder.func);
    builder.ins().call(function, &[]);
    builder.ins().jump(after, &[]);
    builder.switch_to_block(after);
    builder.seal_block(after);
}

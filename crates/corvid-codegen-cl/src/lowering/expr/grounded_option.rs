//! Lowering a grounded `Option` (native grounded option GO-1).
//!
//! A `Grounded<Option<T>>` is a reference-counted heap value whose one
//! slot holds the plain `Option<T>`: null for `None`, the payload's form
//! for `Some`. The runtime keeps its sources keyed by its pointer, so a
//! `None` carries them as a `Some` does. Its layout and type information
//! are the wrapper a `Some` of `Option<Option<T>>` has. This file makes
//! one from a plain option and reads the plain option back out;
//! `crate::grounded_option` lists the uses that reach here.

use super::*;

/// A new grounded `Option` holding `option`, a value of the plain option
/// type `plain` the caller owns. The holder takes that reference and is
/// answered with one reference; its sources are attached by the caller.
pub(in crate::lowering) fn hold_grounded_option(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    option: ClValue,
    plain: &Type,
) -> Result<ClValue, CodegenError> {
    let holder = crate::grounded_option::grounded_option_holder(plain);
    emit_option_wrapper_value(builder, module, runtime, &holder, option, plain, Span::new(0, 0))
}

/// The plain option a grounded `Option` the caller owns holds, with a
/// reference of its own; the holder is released.
pub(in crate::lowering) fn take_grounded_option(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    grounded: ClValue,
    plain: &Type,
) -> ClValue {
    let option = builder.ins().load(I64, MemFlags::trusted(), grounded, OPTION_PAYLOAD_OFFSET);
    if is_refcounted_type(plain) {
        // Null for `None`, which a retain leaves alone.
        emit_retain(builder, module, runtime, option);
    }
    emit_release(builder, module, runtime, grounded);
    option
}

//! `list.append(item)` in native code: the item is stored in place while
//! the list has room, and the runtime's `corvid_list_append` is called
//! only to grow it. The fast path is the one `corvid_list_append` takes
//! itself (`runtime/lists.c`), written where the loop can see it, so an
//! append in a loop costs a compare and two stores, not a call.
//!
//! The offsets are `corvid_list`'s fields (`runtime/list_layout.h`):
//! `length`, then `data`, then `capacity`.

use super::*;

const LENGTH: i32 = 0;
const DATA: i32 = 8;
const CAPACITY: i32 = 16;

/// Append `slot`, one owned reference when the element is counted, to
/// `list`, a live list the caller holds.
pub(in crate::lowering) fn emit_list_append(
    builder: &mut FunctionBuilder,
    module: &mut ObjectModule,
    runtime: &RuntimeFuncs,
    list: ClValue,
    slot: ClValue,
) {
    let flags = MemFlags::trusted();
    let length = builder.ins().load(I64, flags, list, LENGTH);
    let capacity = builder.ins().load(I64, flags, list, CAPACITY);
    let room = builder.ins().icmp(IntCC::SignedLessThan, length, capacity);
    let in_place = builder.create_block();
    let grow = builder.create_block();
    let done = builder.create_block();
    builder.ins().brif(room, in_place, &[], grow, &[]);

    builder.switch_to_block(in_place);
    builder.seal_block(in_place);
    let data = builder.ins().load(I64, flags, list, DATA);
    let offset = builder.ins().ishl_imm(length, 3);
    let address = builder.ins().iadd(data, offset);
    builder.ins().store(flags, slot, address, 0);
    let longer = builder.ins().iadd_imm(length, 1);
    builder.ins().store(flags, longer, list, LENGTH);
    builder.ins().jump(done, &[]);

    builder.switch_to_block(grow);
    builder.seal_block(grow);
    let append = module.declare_func_in_func(runtime.list_append, builder.func);
    builder.ins().call(append, &[list, slot]);
    builder.ins().jump(done, &[]);

    builder.switch_to_block(done);
    builder.seal_block(done);
}

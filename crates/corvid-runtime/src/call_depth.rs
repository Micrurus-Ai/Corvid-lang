//! How deep a program's agent calls may nest, the one limit and sentence
//! both engines use: the interpreter counts its calls against it, and a
//! built program counts its own (`ffi_bridge::call_depth`). A recursion that
//! never reaches its base case therefore stops at the same call, with the
//! same words, on every engine and every machine, before it uses up the
//! stack that runs it.

/// The deepest a program's agent calls may nest. Counted, like a calc's
/// step budget, so the same program stops at the same call everywhere,
/// whatever the size of the stack that runs it.
pub const NESTED_CALL_LIMIT: u32 = 10_000;

/// What a program whose calls nested past `limit` is told.
pub fn calls_nested_too_deep(limit: u32) -> String {
    format!("calls nested more than {limit} deep, so the run stopped; a recursion that never reaches its base case does this")
}

# Every runtime function code generation calls matches the runtime's export (readiness 414)

**What changed.** A new test, `every_declared_runtime_function_matches_its_export`, declares every runtime function code generation calls, reads the declarations back, and compares each with the function the runtime defines: its name, how many parameters it takes, and whether it returns. It reads the runtime's exports from source: every `#[no_mangle] extern "C" fn` in `corvid-runtime` and `corvid-native-runtime`, the ones `macro_rules!` write, and the top-level C definitions in `crates/corvid-runtime/runtime/*.c`. Today 320 declarations from `declare_runtime_funcs` agree, the overflow handler agrees too, and none disagree.

The handler a failed arithmetic operation stops through, `corvid_runtime_fail(kind, line)`, was declared inline in `lower_file`. It is now `declare_overflow_handler`, which lowering and the test both call, so the test checks the declaration lowering actually makes and not a copy.

**Why this way.** A wrong parameter count is undefined behaviour in a built program and shows only if some test happens to call that function. Comparing with the source needs no built runtime and runs in a few milliseconds as a unit test, where the next change to `declare.rs` runs it. Reading a built archive's symbols would give names but not parameter counts.

**Found by** Desktop's architecture review. Checked by changing `corvid_list_reverse`'s declaration to two parameters: the test failed and named it; the change was reverted.

**Tested.**
- The new test passes; the codegen crate's 79 unit tests pass.

**Not tested / not covered.** Six imports are declared outside `declare_runtime_funcs` (three in `refinement.rs`, one each in `expr/mod.rs`, `entry.rs` and `lowering.rs` besides the overflow handler) and are not compared yet. Parameter types are not compared, only counts and whether a value comes back. The whole parity suite was not rerun; no program's lowering changed.

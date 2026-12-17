# A built program lets go of an unused parameter on an early return

**What was wrong.** In native code, an agent that never reads a counted parameter (a `String`, a `List`, a record) let it go only on its last `return`. A `return` inside an `if`, a `for` or a `while` left before that, and the parameter's memory was never freed. The ownership pass put the parameter's drop at the end of the body, before the final `return`, and nowhere else.

`agent early(flag: Bool, unused: List<String>) -> Bool` with `if flag: return true` then `return false` leaked the list when `flag` was true.

**Found** while inlining a lambda into the loop a list method is written as. The loop's function parameter became unused, and `any` and `all` return early, so the loop leaked. The same leak is in any program of that shape.

**Fix.** `dup_drop` puts the drop of each unused parameter before every `return` in the body, however deep, and at the end of a body that falls off without one.

**Tested.**
- `loop_ownership::an_unused_parameter_is_let_go_on_an_early_return` runs an early return in an `if`, a `for` and a `while`, plus the fall-through path, on both tiers, and counts the binary's allocations. Before the fix it failed with 10 allocations and 5 releases; after, it passes.
- The whole parity suite (373), the ownership pass's unit tests, and `cargo check --workspace --all-targets`.

**Not tested.** The older ownership path (`CORVID_DUP_DROP_PASS=0`) does not use this pass.

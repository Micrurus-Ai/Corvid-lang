# A name retyped in a branch is read after it, in a built program

**What.** A program can bind a name in each arm of an `if`, give it another type within an arm, and read it after the `if`:

```corvid
agent main(flag: Bool) -> Int:
    if flag:
        word = 1
        word = "ab"
    else:
        word = "c"
    return word.length()
```

The checker has accepted this since #1379, and the interpreter ran it, but `corvid build` refused it. Now both engines run it. This was readiness items 350 and 511, the same item filed twice.

**How.** Native code gives each binding of another type a local of its own (`retyped_locals.rs`), because every later pass assumes one type per local. It used to give the fresh local to the later binding. The read after the branch then named the first binding, so native code refused it. For a name first bound inside the block, the renaming now goes the other way: the earlier bindings, and every mention of them (including the retyping binding's own value, `word = word.to_string()`), take the fresh local. The binding that ends the block keeps the name's own local. The checker already holds that binding's type the same on every path. The expression walker `corvid_ir::for_each_local_in_expr_mut` is the existing statement walker's own expression visit, exposed, not a second copy.

A name bound *before* the branch and retyped inside it is still refused, by the checker (`E0271`). Which binding a read after the branch sees depends on the path the run took, and no renaming can fix that.

**Found and fixed on the way.** A string first bound in both arms of an `if` inside a loop, and read after the `if`, leaked one value per pass in a built program. This happened with no retyping. Lowering took the first arm's `Let` as a first binding, which releases nothing, and the other arm's as a rebinding, which reads the previous pass's value. That value lived into the next pass, and the first arm replaced it without releasing it. `dataflow/loop_carried.rs` now treats such a local as loop-carried: it is bound before the loop, as a local read after its loop already was, so every binding releases the previous value. The rule is that the local is bound again in its loop outside the block of its first binding. This is its own commit.

**Tested.**

- Three new parity tests in `tests/parity/rebinding.rs`, each running the interpreter and a built binary, comparing results, and checking every allocation is released once:
  - both paths of the branch;
  - a function that captured the first value before two retypings;
  - the branch inside a loop.
- `a_string_first_bound_in_both_arms_inside_a_loop_is_released_each_pass`. Its shape failed with "leak detected: ALLOCS=5 RELEASES=4" before the fix.
- `native_ability`'s refusal test is now `a_local_first_bound_and_retyped_in_a_branch_then_read_after_it_is_native`.
- The full parity suite: 488.
- Codegen lib: 78. Driver lib: 333. IR lib: 55.
- `cargo check --workspace --all-targets` passes.

**Not tested.** A name first bound and retyped inside an `atomic:` block or a `while` loop's body and read after it. The same renaming walks those blocks, but no test holds them.

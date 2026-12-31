# A name bound in a branch can take another type after it

## What it is

Before lowering, native code gives each binding of a name with another type a local of its own (`retyped_locals`). It walks each block with what is known on entry, but a nested block's bindings never reached the block around it. A name first bound in both arms of an `if` was unknown after the `if`, so `word = 1.5` there looked like a first binding and kept the arms' local, and lowering refused a local with two types.

`rename_block` now hands back, with the locals it retyped, the type each local it first bound has where the block ends. The block around it records those, so a later binding of another type is a rebinding and gets a fresh local, as one written in the same block does.

## Decisions

- **Every nested block hands back its end types, not only an `if`'s arms.** A loop's or an `atomic` block's first bindings are recorded the same way; the checker decides which reads after them are allowed.
- **A name first bound in a nested block is first bound in the block around it too.** Review found that an inner `if` binding `word`, then `word = word + 3` and `word = "abc" + ...` in the outer arm, was refused. The outer block knew `word` but did not count it as first bound there, so the `String` binding renamed forward. Now it renames the earlier bindings, in the inner `if` as well, and a read after the outer `if` names the `String`.
- **A type already known outside is kept.** The end type is recorded only for a local the outer block did not know, so a name bound before the branch keeps the refusal it had (`E0271` in the checker, the native refusal by name).

## Tested

On macOS: the new `a_local_bound_in_a_branch_and_retyped_after_it_reads_each_value`, on both paths, which failed to build before the fix; `a_local_first_bound_in_an_inner_branch_and_retyped_in_the_outer_reads_each_value`, on its three paths, which was refused before the review's fix; the other rebinding parity tests (12); `a_local_keeps_one_type_across_a_branch` (3); `corvid-driver`'s native-ability tests (80); `corvid-codegen-cl`'s library tests (88).

## Not tested

- A name first bound in a loop body and retyped after the loop.
- Linux and Windows, until the pull request's run.

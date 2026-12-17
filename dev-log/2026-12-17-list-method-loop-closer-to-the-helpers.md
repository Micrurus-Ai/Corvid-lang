# The loop a list method is written as, closer to the integer helpers

**What.** Native code writes `map`, `filter`, `any`, `all` and `fold` with a function value as a loop. That loop took about 2.1 to 2.3 times as long as the runtime's integer helpers. It now takes about 1.47 times as long. Two changes:

1. **No second copy.** The loop began with `items = list + []`, then ran a `for` over `items`. A native `for` over a list already runs over a snapshot taken before the first item (`corvid_list_snapshot` in `lower_for`). So the list was copied twice. The loop now runs its `for` over the list itself, and the `for`'s snapshot is the one copy. A function that adds to the list it maps still sees the list as it was. That was untested, and is now held by `a_function_that_adds_to_the_list_it_maps_sees_the_list_as_it_was`, run on both tiers.
2. **`append` stores in place.** Every native `list.append(item)` called `corvid_list_append` for each item. Native code now writes that function's own fast path inline (`lowering/expr/list_append.rs`): while `length < capacity`, store the item and add one to the length. It calls the runtime only to grow. This speeds every `append` in a built program, not only this loop.

**Measured.** 2026-12-17, Apple M3, release build of the compiler. The program builds a list of 100,000 numbers. Then, 3,000 times, it maps the list with an integer lambda, filters the result and folds what is kept. It was built once as it is (the integer helpers) and once with the loop forced for the same calls, by a switch that existed only for the measurement and is not committed. Wall-clock for the whole process; all builds give the same answer, 300006000.

| Build | Runs | Fastest | Slowest |
| --- | --- | --- | --- |
| Integer helpers | 10 | 0.76 s | 0.78 s |
| Loop before (two copies, a call per append) | 5 | 1.65 s | 1.69 s |
| Loop without the second copy | 5 | 1.42 s | 1.45 s |
| Loop after both changes | 10 | 1.11 s | 1.27 s |

So the helpers stay for a list of numbers with an integer function, and the roadmap item stays open. Next: size the result once, and inline the lifted body into the loop.

**Considered.** Skipping the copy only when the function cannot reach the list, by walking a lambda's body for captured lists. That was unnecessary, because the `for`'s snapshot already gives the guarantee for every function.

**Tested.**
- The parity suite: 372 tests, each program on both tiers with the binary's allocations counted, including the new test.
- codegen lib: 69.
- `cargo check --workspace --all-targets`.
- The corpus fails only on its deliberate `should_fail/tier_disagree.cor`.

**Not tested.** The timing was not repeated on Linux or under the older ownership path.

# The list-method loop writes a lambda that captures nothing into itself

**What.** When `map`, `filter`, `any`, `all` or `fold` is given a lambda that reads nothing from around it (`n -> n * 2`, `(sum, n) -> sum + n % 7`), native code now writes the lambda's body into the loop. Its parameters are bound to the item (and `fold`'s running value), and the body stands where the call was, so no call is made per item. Any other function value is still called through the value passed. Whether a lambda captures anything is decided by `outage_lift`'s `free_locals`, the rule that already decides what a lifted lambda takes.

The loop's own locals are now numbered from 2^30, clear of the lambda's locals, which `resolve` numbers from zero. That leaves room above for the locals the ownership pass adds.

**Found and fixed on the way.** With the call gone, the loop's function parameter is unused. `any` and `all` return from inside the loop, and the ownership pass let go of an unused parameter only before the body's last `return`. So the loop leaked the function value, and any program of that shape leaked its unused parameter. Fixed in its own change ([dev-log](2026-12-17-unused-parameter-released-on-early-return.md)), with a parity test that failed before.

**Measured.** 2026-12-17, Apple M3, the same program and method as [the previous step](2026-12-17-list-method-loop-closer-to-the-helpers.md): 100,000 numbers; 3,000 rounds of map, filter and fold. The loop was forced by a measurement-only switch, which is not committed. Ten runs each, wall-clock; both builds give 300006000.

| Build | Fastest | Slowest | Typical |
| --- | --- | --- | --- |
| Integer helpers | 0.76 s | 0.78 s | 0.77 s |
| Loop with the lambda written in | 0.78 s | 1.07 s | 0.95 s |

About 1.23 times the helpers, down from 1.47 times. The helpers stay for now. Still open: size the result once, and write in a lambda that captures locals too.

**Tested.**
- The parity suite: 373 tests on both tiers with allocations counted. The tests for lists of text, records and an empty list, and for a function that adds to the list it maps, now go through the written-in body. Before the leak fix, three of them caught the leak.
- codegen lib.
- `cargo check --workspace --all-targets`.

**Not tested.** The timing on Linux.

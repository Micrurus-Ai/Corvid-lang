# A list `map` writes into its own copy

**What.** Native code writes `map`, `filter`, `any`, `all` and `fold` with a function value as a loop (`list_transform_loop.rs`). `map` built a new list and appended each answer to it, while its `for` walked a snapshot of the list. Now, when the answers have the list's own element type, the loop copies the list once (`list.slice(0, list.length())`), walks that copy, and writes each answer over the item it came from (`result[index] = f(item)`), then returns the copy. One list, never grown.

**How.** `IrStmt::For` gains `walks_its_own_copy`. When it is set, `lower_for` takes no snapshot: the list is a copy made for the loop alone. Only the compiler's list-method loop sets it; every `for` a program writes has it `false`. The [proposal](../docs/proposals/a-list-methods-loop-writes-into-its-own-copy.md) planned to name the `for`'s snapshot as a local. That would have made the `for` define a second local, which each ownership pass would have to learn. Making the copy an ordinary `let` gives the passes only forms they already handle. The proposal now records this.

**Measured.** 2026-12-19, Apple M3, release build of the compiler. A list of 100,000 numbers, 3,000 rounds of `map(n -> n * 2)`, `filter(n -> n % 3 == 0)` and a `fold` sum. Integer lists normally use the runtime's helpers, so the loop was forced on them for the measurement by a switch that is not committed. A second uncommitted switch turned the in-place `map` off, to measure the loop as it was. All three builds give 997793. Ten runs each, wall-clock:

| Build | Fastest | Slowest | Typical |
| --- | --- | --- | --- |
| Loop as it was | 0.92 s | 1.05 s | 0.93 s |
| Integer helpers | 0.74 s | 0.76 s | 0.74 s |
| Loop, `map` in its copy | 0.72 s | 0.74 s | 0.73 s |

`filter` is still the appending loop in the third row. The loop now matches the helpers within the spread between runs.

**Decided.** Kept. Integer lists keep the helpers until `filter` is written the same way (with `corvid_list_truncate` to cut its copy to what it kept) and measured. The roadmap item says so.

**Found.** A lambda that can fail, in a list method over text or records, is refused under `try` by native code. That is true on `main` before this change too. Writing a test of an outage partway through the in-place `map` found it. Binding the lambda's answer to a local first did not change it. Filed at the front of its roadmap section.

**Tested.**
- New parity tests in `crates/corvid-codegen-cl/tests/parity/function_values.rs`, each run on the interpreter and as a built binary with the leak check:
  - `map_leaves_the_list_it_maps_and_its_other_names_as_they_were`: the list mapped, and a second name for it, keep their items, and a map of the map's answer is right;
  - `map_writes_a_list_of_floats_into_its_own_copy`.
- The whole parity suite, the `corvid-codegen-cl` library tests, and `corvid-driver`'s `calc_rules_native`, `keyword_free_lambdas` and `builtin_methods_e2e`, including the existing maps of text and records, the empty list, and a function that adds to the list it maps.

**Not tested.**
- An outage partway through the in-place `map`, because native code refuses that program (above).
- Linux and x86-64 timings.

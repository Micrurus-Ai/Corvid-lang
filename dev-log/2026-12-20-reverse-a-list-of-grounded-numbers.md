# Reverse a list of grounded numbers, in native code

`items.reverse()` on a list of grounded numbers ran on the interpreter only. Native code reversed a plain list (since #1084), but its rule for grounded lists still admitted only `append`, `contains`, `first`, `last`, `length` and `slice`.

**What.**

- The rule (`grounded_number.rs`) admits `reverse`. Native `reverse` swaps slots and counts nothing again. A grounded number's sources are kept by its pointer, so each item keeps its sources wherever it moves.
- `sort` is not typed on a grounded list, and `map` is refused earlier, by the function's type. So the list-method refusal is no longer reached by any typed program, and it stays as a guard. Three tests used `reverse` as their refused example:
  - `grounded_refusal_location.rs` now uses `map`;
  - the CLI test now uses `map`, and asserts the sentence the build gives for it;
  - in the driver's table, `reverse` moves to the uses that build, and `map` takes its place among the refusals.

No answer under `corvid serve` changes. The interpreter is unchanged.

**Tested.**

- `parity/grounded_comparisons.rs::a_list_of_grounded_numbers_reverses_as_the_interpreter`: three retrieved numbers, reversed in place, then read by index, compared to a list and asked `contains`, on both engines with the leak count. It failed before the change (the build refused) and passes after.
- The three refusal tests above pass.
- Passed: the crates' tests and the parity suite, listed in the pull request.

**Not tested.** Reading a reversed item's sources back out by name. The test holds the numbers and that nothing leaks; sources follow the pointer by construction.

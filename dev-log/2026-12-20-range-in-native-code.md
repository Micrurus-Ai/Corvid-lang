# `range` in native code

`range(start, end)` ran on the interpreter only, so a built program could not loop over the numbers `for i in range(0, n)`, the most common loop there is.

**What.**

- `corvid_list_range` (C runtime, `lists.c`) makes the `List<Int>` the interpreter makes: the whole numbers from `start` up to, not including, `end`, and an empty list when `end` is not past `start`. The count is worked out without overflow, so `range` over the full span of `Int` is a length, not a wrapped one.
- The lowering calls it with the `List<Int>` type information. The build check admits `range` with its two arguments.

No answer under `corvid serve` changes. The interpreter is unchanged.

**Tested.**

- New `parity/range.rs`, run on both engines with the leak count:
  - loops over a range starting at zero and one crossing zero;
  - a range as a list: appended to, indexed, compared to a literal list;
  - an empty range and one that runs backwards.
  It failed before the change (the build refused `range`) and passes after.
- Passed: the crates' tests and the parity suite, listed in the pull request.

**Found and filed.** A range too large to hold crashes both engines without a Corvid sentence. Checked with `range(0, 9223372036854775807)`, one run each: the interpreter panics with `capacity overflow` (exit 101), and the built program aborts with no message (exit 134). It is on the backend roadmap next to the number methods item, with what stronger looks like.

**Not tested.** A range too large to hold (filed above).

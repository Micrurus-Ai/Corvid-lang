# Number methods that can stop, in native code

`abs` and `pow` on an `Int`, and `sqrt` on a `Float`, ran on the interpreter only. Each can stop the program: `abs` of the smallest `Int` overflows, `pow` overflows or is given a negative exponent, `sqrt` is given a negative number. Built from the [proposal](../docs/proposals/number-methods-that-can-stop.md).

**What.**

- `corvid_runtime::number_methods` gets `int_abs`, `int_pow` and `float_sqrt`, each the answer or the sentence the program stops with. The interpreter's three arms call them (in the other session's area, with its agreement), so the sentences are written once.
- `corvid_int_abs`, `corvid_int_pow` and `corvid_float_sqrt` (new exports) call them for a built program, which stops with `corvid: runtime error: <sentence>, at line N`, as an overflowing `+` does. In a library call they hold the sentence for the host and answer 0; the build plan (`outage_plan`, through `number_method_can_stop`) tests after the statement, so the call unwinds before the 0 is used.
- `native_number_method` now names all nine number methods native code runs.

**Tested.**

- `parity/number_methods.rs` adds each answer where nothing stops (`abs` of a negative, powers with a negative base and a zero exponent, `2^62`, square roots) and each of the four stops, on both engines with the same sentence: `abs() overflows on the minimum Int`, `pow() with a negative exponent …`, `pow() overflows: 2^64 does not fit in Int`, `sqrt() of a negative number (-4) …`. The stops failed before the change (the build refused the methods) and pass after.
- `cdylib_catalog.rs::an_arithmetic_failure_inside_a_library_returns_a_runtime_error` adds `pow` overflowing and `sqrt` of a negative number in a library. Each returns a runtime error naming the sentence, and the next call answers.
- Passed: the crates' tests and the parity suite, listed in the pull request.

**Not tested.** A held stop inside a `try` in a program: arithmetic stops are not caught by `try` on either engine today, and this slice does not change that.

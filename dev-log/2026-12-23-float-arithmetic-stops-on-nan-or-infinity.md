# `Float` arithmetic stops on NaN or an infinity

Readiness item 317. [Proposal](../docs/proposals/float-arithmetic-stops-on-nan-or-infinity.md), approved by the owner in writing on 2026-12-23 for 0.2.7: it changes what a correct program computes.

**What was weak.** `1.0 / 0.0` was an infinity, and `0.0 / 0.0`, `5.5 % 0.0` and `(-1.0).pow(0.5)` were NaN, on both engines. The interpreter's `float_arith` followed IEEE 754 on purpose, and native code emitted a plain `fdiv`. A NaN passed every comparison as false, a page showed it as `NaN`, a prompt showed it to a model as `null`, and the answer could not be written as JSON, far from the line that made it. Since #1223 no text reads as NaN, so arithmetic was the only place a program could make one.

**The change.**
- `corvid_ast::float_arith`: `checked_float_arith(op, a, b)` gives the IEEE answer when it is finite and a `FloatArithFault` otherwise (overflow, division by zero, modulo by zero, or an operand a host passed that is not finite). `FloatArithFault::sentence` names the operation and its values. It sits beside `int_arith`, and both engines and the checker call it.
- Interpreter: `float_arith` calls it and stops with the new `InterpErrorKind::FloatArithmetic`. That kind prints as `Arithmetic` does, and is kept apart only so the compiler can warn of these stops instead of refusing them. `Float.pow` stops through `number_methods::float_pow`, which now returns `Result`.
- Native code: after each `fadd`, `fsub`, `fmul`, `fdiv` and remainder call, `check_float_answer` tests `|answer| < inf` and branches to a cold block that calls `corvid_float_arith_failed(op, left, right, line, held)`. `corvid_float_pow` takes the line and stops as `sqrt` does. In a library, `outage_plan` names `Float` arithmetic, a `Float` compound assignment and `Float.pow` as operations that can fail, so their failures are held for the host as an `Int` overflow's are.
- Checker: `constant_float.rs` folds constant `Float` arithmetic with the same function and warns, `W0215`, on arithmetic that always stops and on a divisor written as zero. A constant calc call that reaches such a stop, evaluated while compiling, gets the same warning (not `E0269`), because a program that compiled must keep compiling for the stability page's period.
- A local ONNX model whose answer holds a number that is not finite gives `RuntimeError::LocalModelUnusable`, an outage of kind `Unusable` that `try` can retry or catch. Both engines call `Runtime::call_model`, where the check is.
- The book's types chapter, the release note, the proposal (status, the owner's four answers, negative numbers stated), and what works today (the browser build does not check yet).

**Alternatives.** Keeping IEEE, an opt-out attribute, `Option<Float>` from every division, checking once per expression, and the processor's exception flags. Each is in the proposal with why it lost. Checking once per expression gives wrong answers: `1.0 / (1.0 / 0.0)` would come out as `0.0`, and `parity/float_stops.rs::each_operation_is_checked_where_it_is_made` holds that it stops.

**Cost, measured.** The check costs far more than a few percent in a tight loop. Two programs were built natively, once from the code before this change (main plus #1234) and once with it, and each was run 5 times, the two versions taking turns. The runs were on WSL on an Intel Xeon Silver 4208 at 2.1 GHz, on 2026-12-23, with other builds running on the machine at the same time, so the spread is wide.

| Program (50 million iterations) | Before, median (range) | After, median (range) | Extra |
| --- | --- | --- | --- |
| `total = total * 0.5 + 1.25` (2 `Float` operations) | 0.39 s (0.37–0.45) | 0.54 s (0.51–0.65) | +38% |
| `total = (total * 0.999 + x * 1.0001) / 1.0000001 - 0.5` (5 operations) | 0.96 s (0.90–1.07) | 1.37 s (1.33–1.57) | +43% |

That is about 1.5 ns, or 3 cycles, per `Float` operation, not the near-zero the proposal estimated. The test itself is two instructions. The rest is probably the failing block's call, whose five arguments are set up beside a value Cranelift then has to keep alive across a branch in every iteration. Ways to make it cheaper without changing any answer, none of them built: keep a running "all finite" flag through a statement and branch once at its end, then recompute which operation failed on the cold path (the flag still catches an infinity that turns finite later, because it is set where the infinity is made); move the argument setup into the cold block; or skip the check where the compiler can prove an operation finite. Reported to the owner before merging.

**Found while doing this.** In the PR body, under "For the readiness list".

**Tested.** All runs were in WSL on 2026-12-23.
- **Seen failing first.** With the source changes reverted and the new tests kept, these failed: five parity tests (the `float_stops` stops, `number_methods`' `pow` stops, and the entry `0.0 / 0.0` stop), three of the four tests in `corvid-driver/tests/float_arithmetic_always_stops.rs`, and `model_calls.rs::a_model_answer_that_is_not_finite_is_an_unusable_reply`. The tests for finite answers (negative numbers included) and for arithmetic that can succeed passed before and after, as they should.
- **After the change.** These passed:
  - unit tests of `corvid-ast`, `corvid-vm`, `corvid-types` and `corvid-codegen-cl` (`--lib`), `corvid-runtime`'s `number_methods`, and `corvid-driver`'s `error_reference` (which regenerated `errors.md`);
  - 42 tests in `corvid-driver`: `float_arithmetic_always_stops`, `builtin_methods_e2e`, `constant_arithmetic`, `calcs_at_compile_time`, `native_run_time_errors` and `the_browser_checker_agrees`;
  - 9 tests in `model_calls`;
  - 56 parity tests (every `float*`, `number_methods::`, `entry::` and `decimal::` test), each on the interpreter and as a built binary;
  - `cdylib_catalog::an_arithmetic_failure_inside_a_library_returns_a_runtime_error`, now with a `Float` division, a compound assignment and `pow` held in a library;
  - `cargo check --workspace --tests`;
  - `corvid verify --corpus tests/corpus`, which exits 1 only on the deliberate `should_fail/tier_disagree.cor`.

**Not tested here.**
- The rest of the workspace's tests (the full `corvid-cli` suite, every parity test outside the four groups above, `corvid-driver --lib` in full) are left to CI under `full-ci`.
- The browser build is not changed (readiness list).
- A served route that stops on `Float` arithmetic is answered as one that stops on `Int` overflow; no new test holds that.

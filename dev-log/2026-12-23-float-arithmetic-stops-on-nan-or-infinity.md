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

**Cost, measured.** Two programs were built natively: once from main (#1234 included) without the check, and once with it. Each was run 5 times, the two versions taking turns, and wall time was taken. The machine was WSL on an Intel Xeon Silver 4208 at 2.1 GHz, with other builds running on it at the same time (load average about 5 on 4 cores), so single runs vary by up to a third.

*First version, one test after each operation (2026-12-23).*

| Program (50 million iterations) | Before, median (range) | After, median (range) | Extra |
| --- | --- | --- | --- |
| `total = total * 0.5 + 1.25` (2 `Float` operations) | 0.39 s (0.37–0.45) | 0.54 s (0.51–0.65) | +38% |
| `total = (total * 0.999 + x * 1.0001) / 1.0000001 - 0.5` (5 operations) | 0.96 s (0.90–1.07) | 1.37 s (1.33–1.57) | +43% |

The owner asked on 2026-12-24 for it to be made cheaper before merging. The machine code showed the cause. The test is two instructions, but its failing path called the runtime with the two operands, and that call could return. So Cranelift kept every value used after the test alive across a call and copied the `Float`s between registers, putting up to 8 extra register moves a loop iteration on the chain each iteration waits for. A first try, a running "all finite" value with one branch per expression and a cold path that rebuilds the operations in compiled code, measured no better (+44% and +41%): the optimizer merged the cold path's operations with the hot ones, so the hot answers stayed alive for it.

*What was built, the version this pull request merges (2026-12-24).*
- **One test per tree.** A tree of `Float` arithmetic whose leaves are only literals and locals adds `a - a` for each answer to a running value. That value is NaN exactly when one answer is not finite, so one compare and one branch at the tree's root test the whole tree.
- **The failing operation is found on the cold path.** Only when the test fails does the cold path pass the tree's leaves to the runtime, with the tree written as a short program (`corvid_float_tree_failed`). The runtime works the tree out again with the interpreter's arithmetic and stops naming the first operation that failed, in the order they ran, and its values. So nothing the hot path computed is kept for the cold path.
- **Every failing call is set up only on the cold path and ends the run.** The arguments are set up there, and the call is followed by a trap, so no value is live across it. A `Float` operation outside such a tree (one with a call or a list read among its operands) is still tested where it is made, and its failing call now ends the same way. In a library each operation is still tested and held on its own.
- **Skipping the test where an operation is provably finite** was not built. After the two changes above, the remaining cost is a move, a subtract and an add per operation, none of them on the chain each iteration waits for.

| Program | Before, median (range) | After, median (range) | Extra |
| --- | --- | --- | --- |
| 2 operations, wall time, 5 runs | 0.35 s (0.33–0.39) | 0.31 s (0.29–0.42) | −11% (noise) |
| 5 operations, wall time, 5 runs | 0.73 s (0.69–1.10) | 0.76 s (0.71–1.05) | +4% |
| 2 operations, CPU time, 11 runs | 0.28 s (0.27–0.34) | 0.29 s (0.28–0.31) | +4% |
| 5 operations, CPU time, 11 runs | 0.68 s (0.65–0.81) | 0.74 s (0.68–0.83) | +9% |

CPU time (`%U`) was taken because the machine was busy, and it varies less than wall time. On it, the 5-operation loop costs about 9%. That loop does nothing but `Float` arithmetic, so 9% is the most this costs. The disassembly of that loop shows the multiply, add, divide and subtract chain with no extra moves on it.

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
- **After making it cheaper (2026-12-24).** These passed:
  - the 57 parity tests of the `float*`, `number_methods::`, `entry::` and `decimal::` groups, including the new `float_stops::the_failing_operation_is_named_when_several_share_a_tree` (`a * b + c / d` where only the division fails; two failing operations, where the first to run is named; and a tree with a list read in it, which must stop at the division before the read);
  - `float_arithmetic_always_stops` and `native_run_time_errors` (5 tests);
  - the library test with its `Float` cases;
  - the runtime's `tree_tests`, `cargo check --workspace --tests`, and the corpus check (results in the PR).

  The new parity test is not a fix, so it was not seen failing first: it holds that the cheaper form still names exactly the operation the per-operation form named.

**Not tested here.**
- The rest of the workspace's tests (the full `corvid-cli` suite, every parity test outside the four groups above, `corvid-driver --lib` in full) are left to CI under `full-ci`.
- The browser build is not changed (readiness list).
- A served route that stops on `Float` arithmetic is answered as one that stops on `Int` overflow; no new test holds that.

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

**Cost.** BENCHMARK

**Found while doing this.** In the PR body, under "For the readiness list".

**Tested.** TESTED

**Not tested here.** NOTTESTED

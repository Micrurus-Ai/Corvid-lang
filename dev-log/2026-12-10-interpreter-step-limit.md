### The interpreter can evaluate one expression under a step budget (calcs at compile time, slice 1)

**Why.** The [proposal](../docs/proposals/calcs-at-compile-time.md) has the compiler evaluate a constant expression that calls a calc by running the interpreter on it. A calc can loop, so the interpreter needs a way to stop that does not depend on the clock.

**What changed.**

- **A step budget.** An interpreter may carry a count of expressions it may still evaluate, shared with the interpreters of the calcs and agents it calls. `eval_expr` spends one step per expression and ends with `InterpErrorKind::StepLimit` when none is left. A run of a program sets no budget, and nothing is counted.
- **A depth limit, under a budget only.** Each nested call nests the interpreter's own stack. A budgeted evaluation stops at 200 nested calls with the same error.
- **`evaluate_constant(ir, expr, runtime, steps)`** returns the value or the error, and the steps used. It blocks, on a thread of its own with a 512 MB stack reserved, so the compiler can call it from inside an async runtime or outside one.
- `StepLimit` is not an outage, so a `try` in a calc cannot catch it and turn "not known while compiling" into an answer.

**Found.** The first test of a recursive calc killed the test process: the stack overflowed at about 150 nested calls on a test thread, long before the step budget ran out. A step budget alone would have let a recursive calc crash the compiler. The depth limit and the dedicated stack come from that. The same overflow is possible in an ordinary run of a deeply recursive program on a small stack; that is filed below, not fixed here.

**Filed.** Deep recursion in a running program overflows the interpreter's stack instead of failing with an error that names the call. It belongs with the run-time failures in the market-readiness list and is added there with the slice that uses this.

**Design.** Steps and depth are counted, never timed, so the compiler's answer is the same on every machine: one test checks that the same expression uses the same number of steps each time, and that a budget one step short stops it. The limits themselves (1,000,000 steps per evaluation) belong to the caller, the next slice.

**Tested.** An expression of nested calc calls gives the program's value; a certain failure gives the run's own error; a loop over the budget, a loop that never ends and a recursion a million deep are each stopped with `StepLimit`; step counts repeat exactly; a run has no limit; and the call works from inside an async runtime. Nothing in the compiler calls this yet.

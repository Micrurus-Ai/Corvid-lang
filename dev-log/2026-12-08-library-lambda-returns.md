### A failure inside a lambda inside a library returns to its host (LF-4b, LF-4 complete)

A lambda compiles to an anonymous function whose body is one expression, with no statement after an operation to test the slot. So a division by zero inside `[a, b].map(fn (n) -> 100 / n)`, or a call to an agent that fails, trapped, and inside a library that ended the host. It now returns `CORVID_CALL_RUNTIME_ERROR`.

**How:**
- **Lifting:** in a library build, the arm lifter also lifts a lambda body that can fail or trap into an agent taking the lambda's parameters and the locals it captures, using the same `free_locals` as `match` arms. The body becomes a *checked* call of that agent, so its operations unwind there, and the call never stops the program on a held failure.
- **Testing after:** the plan counts every closure call (`ClosureLocal`, `ClosureValue`) and every native list transform (`map`, `filter`, `any`, `all`, `fold`) as able to fail, so the expansion tests the slot after each. A closure is counted wherever it is called, since which one runs is not known there.
- **Native subset:** `native_lambda_locals`, which decides whether a lambda compiles natively, accepts the lifted body: a checked agent call passing integer lists through.
- **Later items:** a later item's callback after a held failure unwinds at its first test, and a tool or prompt in it never runs (`library_stop_held`).

**Found and fixed:** `IrOutage::Checked` sets a one-shot "this operation is tested next" mark for its inner expression. When the inner expression did not take it (a Decimal method, a list transform), the mark stayed set, and the next operation lowered would take it. Lambdas compile inline, in the middle of the outer function, so the first arithmetic in a lambda could have held its failure with nothing testing after it. The mark is now cleared once the inner expression is lowered.

**Docs:** the exported ABI reference's failure section, which had grown into one long sentence, is now a short structured section: statuses, direct calls, which failures return, startup. It ends with the rule that only compiler-bug internal errors still stop.

**Proof:** `a_failure_inside_a_lambda_inside_a_library_returns_a_runtime_error` covers:
- `map` dividing by zero;
- `filter` dividing by zero;
- `fold` with a lambda calling an agent that divides by zero;
- an agent calling a lambda by name.

Each returns the error, then answers correctly.

LF-4 is complete. With LF-1 to LF-3, a failure a program can cause inside a library now returns to its host.

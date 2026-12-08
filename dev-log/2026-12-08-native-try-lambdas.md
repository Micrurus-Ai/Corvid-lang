### A `try` catches an outage raised inside a lambda in native code (TE-3f)

A native build refused a `try` that could reach a failing call inside a lambda, such as `try items.map(fn (n) -> lookup(n)) else fallback`, so the program ran on the interpreter. It now compiles, and the `try` catches on both tiers.

**How**, reusing what library failures LF-4b built:
- **Lifting:** the lifter lifts a lambda that can raise an outage into an agent over its parameters and captures, in any program with a `try`. It asks about a `try` before lifting, because a `try` that reaches an unlifted lambda does not yet count as catching natively.
- **Testing:** the plan's `closures_can_fail` (in a library, or a program with a lifted lambda) makes closure calls fail-able. `runs_failing_callback` marks the list methods (`map`, `filter`, `any`, `all`, `fold`) the expansion tests after.
- **Catching:** the plan reads a lifted lambda's checked call as hoisted, so a `try` around it catches natively.

**Found and fixed: later items ran after a failure.** The native list helpers call the callback for every item, where the interpreter stops at the first failure. So after an item's lambda failed, later items still ran, tool calls included. A lifted lambda's function now tests the slot first and returns at once while a failure is held. This also closes the same gap LF-4b left in libraries.

**Proof** (`parity/outages.rs`):
- a `try` around `map` and around an agent calling a closure, both under the leak detector;
- `no_later_item_runs_after_a_lambda_failed`: the binary's trace holds one call of the failing tool. With the check removed it held three, which confirms the test catches the bug.

What remains of the widening is a `parallel` statement's arms.

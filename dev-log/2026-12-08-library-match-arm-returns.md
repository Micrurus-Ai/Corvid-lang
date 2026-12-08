### A failure in a `match` arm, a guard or parallel work inside a library returns to its host (LF-4a)

A `match` arm or guard is an expression with no statement after it, so an operation there that failed (integer arithmetic, a list read, a Decimal operation) could not be hoisted and tested. It trapped, and inside a library that ended the host.

**How:**
- The arm lifter already moved an arm or guard containing a failing *call* into an agent of its own, whose returns unwind (TE-3).
- In a library build it now uses the library plan and also lifts an arm or guard that can *trap*, through the new `OutagePlan::can_fail_or_trap`.
- The lifted agent hoists and tests its operations like any agent, and the arm's call is checked after the `match`.

**Design choice:** a new predicate rather than widening `can_fail`, because `can_fail` also decides whether a `try` is lowered as native outage handling. A `try` around plain arithmetic would have changed its lowering, though no `try` takes a library failure.

**Checked:** `parallel:` arms and `parallel for` bodies were already lifted into agents, and a probe showed they hold. They now have a regression test.

**Not yet (LF-4b):** lambdas, the one position left. A lambda compiles to an anonymous function with a bare expression body. The design, written in the proposal:
- lift a failing lambda body into an agent over its parameters and captures;
- make the body a checked call to that agent;
- test the slot after every closure call and every callback-running builtin.

**Proof:**
- `a_failure_in_a_match_arm_or_guard_inside_a_library_returns_a_runtime_error`: a division by zero in an arm and an overflow in a guard each return the error, then `"20"` and `"over"` come back.
- `a_failure_in_parallel_work_inside_a_library_returns_a_runtime_error`: a division by zero in a `parallel:` arm and in a `parallel for` body each return the error, then `30` comes back.

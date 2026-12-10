### Constant `Int` arithmetic that cannot succeed is a compile error (calc Phase 3, first slice; market readiness 24)

**Why.** `9223372036854775807 + 1` and `10 / 0` compiled, and stopped the program when the line ran. Corvid's arithmetic is checked everywhere, so the failure was certain from the source; finding it only at run time is the kind of surprise the language removes elsewhere.

**What changed.**

- **One function for `Int` arithmetic.** `corvid_ast::checked_int_arith(op, a, b)` gives the result or a named fault (overflow, division by zero, modulo by zero). The interpreter's `int_arith` now runs through it, and the checker evaluates constants through it, so what the compiler says a constant expression does is what running it does. The native tier emits the same checks as machine code and is held to the interpreter by the parity tests, as before.
- **The check.** In `check_binop`, when both operands are `Int` constants and the operation faults, the error (`E0268`) names the values and the fault: "`9223372036854775807 + 1` can never succeed: it is integer overflow, a result that does not fit in an `Int`". It is reported once, at the operator that fails; an expression built on a faulted one is not evaluated.
- **What a constant is,** in this slice: an `Int` literal, `-` or `+` before one, and `+ - * / %` between constants. Names and calls are not followed.
- **Refinements see the value.** `constant_value`, which the refinement checks use, now evaluates through the same evaluator, so `Search("dune", 20 + 40)` is held to `between(1, 50)` as `60` is. Its own copy of "a literal or a negated literal" is gone.
- **`@wrapping`.** In an agent that asks for wrapping arithmetic, `+`, `-` and `*` wrap and are not refused. Division and remainder still fault there when run, so they are still refused.
- **Where it would never run.** `false and (1 / 0 == 0)` is refused too. The arithmetic is wrong wherever it stands, and a line that is dead today is live after the next edit.

**Design.** This is the part of Phase 3 that needs no evaluator for `calc` bodies: it fixes item 24 now and puts the shared arithmetic function in place that the calc evaluator will use. The step limit and calcs on constant arguments are the next slice. Considered: folding the constant into the program (leaving the value in place of the expression). Not done: the check finds certain failures; changing what is compiled is a separate decision with replay and cost in view.

**Existing tests.** Eight tests wrote a fault as constants to exercise the run-time trap (five native parity tests, three interpreter tests): `return 10 / (3 - 3)`, `9223372036854775807 + 1`, and the short-circuit tests' `false and (1 / (3 - 3) == 0)`. Each now binds an operand to a name first, so the fault still happens when run and the test still tests the trap. Names are not followed in this slice; when they are, those tests take the value as a parameter.

**Three tiers.** The checker is shared, so a constant in a route handler, a page's logic or an agent's steps is checked the same way, in `corvid check`, the editor and the playground.

**Tested.** Driver tests: each fault is refused with its values, including through nested constants, once; arithmetic that succeeds, depends on a run-time value, is `Float`, or is in an `@wrapping` agent compiles; a refinement sees the value of constant arithmetic; the interpreter gives the same results and the same three faults at run time. A unit test holds the shared function's edges. The checker, interpreter and native arithmetic suites were run after the change.

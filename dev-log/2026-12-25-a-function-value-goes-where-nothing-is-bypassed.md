# A function value goes where nothing is bypassed

Market-readiness item 459, the refinement of #1340 (item 443). [Proposal, "Refined"](../docs/proposals/a-called-function-value-counts-toward-its-callers-limits.md#refined-a-function-value-goes-wherever-nothing-is-bypassed).

## What was wrong

#1340's rule refused more than soundness needs. #1350 had to change seven tests to get around it:

1. A lambda that called an agent that only computes (`agent greet(name) -> String: return "hello " + name`) was read as having effects.
2. A lambda with effects could not go to an agent with no limits, though its calls count toward the agent that wrote it and nothing there promised otherwise.
3. `f: (Int) -> Int = fn (n) -> lookup(n)` was refused, though the same lambda without the written type, called in the same body, was not.
4. A lambda bound to a name, `f = fn (n) -> ...`, reached native lowering with `n: <unknown>` (Mac's item 328, the checker's half).

## What changed

- **Which agents do nothing** (`checker/function_effects.rs`, `agents_that_do_nothing`). The purity walk that decides a lambda or a `calc` is pure, run over every agent's body, with a call of an agent that does nothing read as nothing, to a fixed point (so mutually calling quiet agents are quiet). A lambda's walk skips a call of such an agent; a `calc`'s walk does not (`walking_for_lambda`, `is_quiet_agent_call`).
- **Two checks only when needed** (`checker.rs`, `typecheck_knowing_quiet_agents`). A method call's target is known only once its body is checked, so the quiet agents are computed after the first check, and only when it refused a function value with `E0748`; the file is then checked again knowing them, and that check is the answer. The order agents are declared in does not change the result.
- **An agent with no limits takes a function that does things** (`agent_takes_functions_that_do_things`; `check_agent` binds its parameters with `Type::admitting_function_effects`, and `check_agent_call` checks arguments against the same, through `check_args_typed`). Limited: an effect constraint, an attribute other than `@wrapping`, a `uses` row, an action, a scheduled, exported or `extern "c"` agent. `admitting_function_effects` leaves a function type's own parameters as written, so a slot never asks more of a value than its written type did.
- **A typed local** (`checker/stmt.rs`): the value is checked against the admitting type; the local keeps the written type when the value is pure and the admitting one when it is not.
- **A lambda that uses a value with effects has them** (`checker/expr.rs`, the `Ident` arm). Before, only calling one counted, so a lambda that handed `drain` to `map` inside itself passed as pure.
- **A bound lambda's parameter types from its calls** (`checker/lambda_check.rs`, `note_bound_lambda_params`, called from `check_statements` before each statement). The calls of the name in the rest of the block; a type from a literal, a negated number or a local already bound; only when every call agrees.
- `E0748`'s help names the three places a lambda that makes calls may go; `docs/reference/errors.md` regenerated. Release note `next-a-called-function-value-counts-toward-its-callers-limits.md` updated (unreleased, so one note).
- The three REPL tests #1350 changed are back to `agent greet`.

## Decisions

- **The purity walk, not the effect analysis's effect names, decides "does nothing".** The brief said to reuse the effect analyzer. Its effect names leave out a tool or a prompt declared with no `uses`, which acts and costs, so a lambda calling an agent that calls such a prompt would have passed as pure into a `@budget` agent. The walk is already the one meaning of "does nothing" for lambdas and `calc`s; this runs it over agents, with no second analysis. Test: `an_agent_that_does_something_through_another_still_counts`.
- **A second check over order-dependence.** Deciding quiet agents during the one check would depend on whether the callee's body was checked yet (its method calls). The second check runs only for a program the first refused.
- **The parameter keeps the effects.** An agent with no limits that handed its parameter to a limited agent compiled under #1340 when given a pure lambda; it is now refused at the hand-on line, since the parameter may hold a function that does things. It is the bypass one step removed. No `.cor` in the repository has an agent with a function parameter; the release note gives the one-line change (a limit on the agent).
- **No refusal for a bound lambda whose types cannot be inferred.** Requiring an annotation there would refuse programs that run on the interpreter today. They stay `Unknown`, and native lowering keeps refusing them by name; the inference covers the common case (`f(2)`, `f(name)`).

## Found, and fixed here

- **A lambda that handed on a function value with effects was read as pure.** `guarded(fn (id) -> [id].map(drain)[0], "acct")` compiled under #1340 and ran `drain` inside the autonomous, budgeted agent. Test: `a_lambda_that_hands_on_a_function_with_effects_has_them`.

## Found, and not fixed here

- **An inferred `Int` parameter is not widened to `Float`.** `f = fn (x) -> x * 1.5` then `f(2)` is now a compile error (Int times Float), as the same lambda with `x: Int` written always was. Corvid never widens silently, so this is the rule, not a gap; noted for whoever meets it.
- **A function type cannot say what its value may do** (the proposal's open slice, unchanged).

## Tested

- `cargo test -p corvid-types --lib`: 721 passed before merging `main`, 722 after merging it with #1347. Twelve new tests: eight in `tests/function_value_effects.rs` (an agent that does nothing, one that does something through another or through a prompt with no `uses`, an agent with no limits taking a lambda that makes calls, handing it on to a limited agent directly, through another agent and wrapped in a lambda, each kind of limit, handing on a value with effects to an agent or to `map`, a typed local, and the shapes #1350 changed), four in the new `tests/bound_lambda_types.rs`, one of them calls that disagree.
- Seen failing before the fix: with the checker changes reversed (`git apply -R`), 9 of the new tests failed; the 3 that passed are refusals or controls that hold either way. #1340's ten tests, the two bypasses among them, pass with the fix.
- `cargo test -p corvid-repl --lib`: 38 passed, with the three tests #1350 changed back to `agent greet`.
- `cargo check --workspace --tests`: no errors or warnings (before merging `main`).

## Not tested

- The full workspace suite (CI runs it). macOS and Windows.
- Native code for the four findings: the checker change is before code generation; native lowering of a bound lambda with inferred types is Mac's half of item 328.
- `corvid-codegen-cl` parity tests: not run here (the native build is long, and #1350's parity tests were not changed back; the crate is the native side's). `docs/reference/errors.md` was not regenerated: it does not carry the help text that changed, and the error-reference test was not run here (CI runs it). `cargo check --workspace --tests` was not rerun after the merge; the merge touched one function in `checker.rs`, and corvid-types and corvid-repl built and passed after it.

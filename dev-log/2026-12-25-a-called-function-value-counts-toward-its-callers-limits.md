# A called function value counts toward its caller's limits

Market-readiness item 443, found with #1337 (item 439). [Proposal](../docs/proposals/a-called-function-value-counts-toward-its-callers-limits.md).

## What was wrong

The effect analysis read a call of a function value as doing nothing. A lambda's calls count toward the agent where it is written, so a lambda written in an agent with no limits, passed to an `@trust(autonomous)` `@budget($0.10)` agent that called it, ran a dangerous, fifty-cent tool there, and the program compiled. `@trust`, `@budget`, approval counting, `E0747` and `uses` could all be walked past this way, and so could the purity of a `calc` that took a function parameter.

## What changed

- **`Type::Function` carries `has_effects`** (`types.rs`). A written function type, a `calc` as a value and an imported `calc` have none; a built-in method's function parameter (`builtin_methods.rs`, a table query's `where` and `nearest`, `rerank`) admits them, because the method calls the value where the call is written. A value with effects fits only a type that admits them, and never a slot of unknown type; `holds_function_with_effects` and `without_function_effects` say whether a type holds one and what it would be without.
- **One meaning of "does nothing outside itself"** (`checker/fn_check.rs`). The walk that refused an impure `calc` now returns its findings (`purity_findings_expr`), and `check_lambda` uses it to decide whether a lambda has effects. The walk also sees a tool, prompt or agent called as a method, through `Checked::method_calls` from #1337 (no second resolution).
- **A lambda that calls a value with effects has them** (`check_function_value_call` sets `calls_value_with_effects`, which `check_lambda` saves and restores around the body). An argument with effects to a callee of unknown type is refused.
- **The refusal, `E0748`** (`errors/error_kind.rs`, `checker/function_effects.rs`). Written where a written function type takes it, the lambda is refused at its first call, which the message names, and read as fitting so the refusal is said once. Anywhere else (a local passed on, a record field, a value returned, an assignment, a list element), the 28 checker sites that reported a plain type mismatch now go through `Checker::mismatch`, which says when only a function value's effects differ instead of "expected `(Int) -> Int`, got `(Int) -> Int`". A `return` does the same through `only_effects_differ`.

## Decisions

- **The type carries it, not a second flow analysis.** Checking at each call site (option 2 in the proposal) would track where every function value travels beside the type checker, which already does; and records and returned values would still need the type rule. The type follows the value through locals, lists, options, records and other lambdas with no new code per path.
- **No new syntax in this slice.** A written function type with no effect clause already means "no effects", which every function type in the repository wants. Writing what a function type may do (`(String) -> Int uses transfer_money`) is grammar shared with the interface side, so it is proposed first; it is the second slice in the proposal.
- **Built-in methods keep taking a lambda with effects.** `ids.map(id -> describe(id))` is common and was already counted toward the agent that writes it. Narrowing it would refuse safe, ordinary code.
- **Conservative where it is cheap to be.** A lambda that only builds another lambda with effects is read as having them; a lambda parameter written without a type does not take a value with effects. Both refuse a little more than needed, never less.

## Found, and fixed here

- **A `calc` could call a tool, prompt or agent declared in an `extend` block, as a method** (`account.settle()`), and compile: its purity walk looked only at calls by name. Now refused, `E0223`, as the same call by name is. Test: `a_tool_called_as_a_method_is_a_call_that_has_effects`.

## Found, and not fixed here

- **A function type cannot say what its value may do.** An agent that needs to take a step function that calls a model must take the step's result instead, or make the call itself. Stronger: `(String) -> Int uses transfer_money`, with the receiving agent's limits counting the value's effects at each call. For the readiness list; second slice of the proposal.

## Tested

- `cargo test -p corvid-types --lib`: 709 passed, after merging `main` with #1337. New `tests/function_value_effects.rs` (10 tests): a lambda that calls a dangerous tool passed to an `@trust(autonomous)` agent, and one that calls a costly prompt passed to a `@budget($0.10)` agent (the two bypasses); the same through a local, through another lambda, into a record field, returned, into a `calc`, and through a parameter of unknown type; a tool called as a method in a lambda and in a `calc`; and, as controls that must compile, pure lambdas passed to an autonomous, budgeted agent, kept in a record and given to `map`, and a lambda with effects given to `map` (whose cost still reaches the writer's `@budget`).
- Seen failing before the fix: with the checks switched off (assignability ignoring effects, the lambda refusal, the unknown-callee refusal, the method call in the walk), 8 of the 10 new tests failed; the 2 that passed are the controls that must compile.
- `cargo check --workspace --tests`: no errors or warnings. `docs/reference/errors.md` regenerated (`E0748`); the error-reference tests pass. Corpus gate: only the deliberate `tests/corpus/should_fail/tier_disagree.cor` diverges (exit read as 0 through WSL, the known quirk). `corvid check examples/trail_guide/src/main.cor`, the one example that passes lambdas to written function types: no errors.

## Not tested

- The full workspace suite (CI runs it). macOS and Windows.
- Native code: this is a check at compile time, before code generation, so the same on both engines; no run-time path changed.

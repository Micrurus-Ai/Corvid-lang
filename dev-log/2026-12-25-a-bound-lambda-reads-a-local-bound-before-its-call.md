# A bound lambda reads a local bound before its call

Market-readiness item 475, found by Mac in #1358: `loud = text -> text + mark`, then `word = "b"`, then `loud(word)` left `text` unknown, so native code refused the program. #1355's inference read a local's type only when the local was already typed where the lambda is written.

## What changed

- **A lambda waits for the locals its calls read** (`checker/lambda_check.rs`, `bound_lambda_waits`; `checker/stmt.rs`, `check_statements`). When a call's argument is a local bound after the lambda and before the lambda's first use, the lambda's statement is checked just before that first use. Its calls are then read with each local's type as the checker has it there: the checker's own `local_types` at the call, not a second scope model or a guess from the binding's text. So `word = mark + "b"` counts as well as `word = "b"`.
- **A local bound again before the call counts for nothing** (`bound_between`, used by `type_known_before_checking`). A local typed where the types are read, and bound again between there and the call, gave its earlier type before this change: `word = 1`, `echo = x -> x`, `word = "b"`, `echo(word)` made `x` an `Int`. Now that call reads `word` where the lambda is checked, past the rebinding, and `x` is a `String`; where the lambda cannot wait, the parameter stays unknown.
- "Every call agrees" is unchanged; anything not certain stays `Unknown`.

## Decisions

- **Check the lambda later, not guess the later local's type.** Reading `word = "b"`'s value as text would cover literals only and would be a second way to type a binding. Checking the lambda where its first use is gives the real checked type of anything bound in between.
- **It waits only where its meaning cannot change.** Only plain bindings (`name = value`) may stand between the lambda and its first use; none of them may bind a name the lambda's body reads (a lambda captures by value where it is written, `lambda_capture_is_snapshot_but_cells_share`); and the body may read no `Weak` value, whose freshness depends on what ran in between. Otherwise it is checked where it is written, as before. Statements that are not bindings could hold an `approve` or a call that changes what the body's check sees, so they are not waited past.
- **Where a binding is**: a resolver name for the local that is not a read of it (`names_used`). This covers `name = value`, loops, destructuring and the rest from the resolver's one record, with no list of binding forms to keep in step.
- Running order: the lambda is checked out of source order only in the checker; lowering and the interpreter run it where it is written.

## Found, and fixed here

- **A local bound again before the call gave its earlier type** (above). Test: `a_local_bound_again_before_the_call_gives_the_type_it_has_at_the_call`, which failed before the fix by inferring `Int`.

## Found, and not fixed here

- **A built program crashes when a local is bound again with another type.** `word = 1`, then `word = "a" + "b"`, then `return word == "ab"` passes the checker and runs on the interpreter. The binary `corvid build` makes is killed by a signal, with no output (`status=None` in the parity harness). This happens with no lambda in the program. Native lowering (`lowering/stmt.rs`, `IrStmt::Let`) reuses one variable for the local and refuses only when the Cranelift type differs. An `Int` and a `String` are both `i64` there, so it is not refused, and the text is then handled as a number or the other way round. That is a wrong-results or memory-safety bug on the native tier. It needs a decision: the checker refuses binding a local again with another type, or native lowering gives each binding its own variable. Filed for the readiness list, for Mac (native) and the checker. No parity test is added for that shape here, because it would test this crash and not this change.

The bound-lambda shapes below stay unknown, so native code still refuses them by name, saying the type to write:

- A local bound inside the same nested block as the call (`if flag:` then `word = "b"` then `loud(word)`). A local bound before that block counts.
- A lambda with something other than plain bindings between it and its first use, or whose body reads a name bound again before its first use.
- An argument that is a call, `loud(greeting())`. This is the shape Mac's refusal test in #1358 uses.

## Tested

- `cargo test -p corvid-types --lib`: 729 passed. There are seven new tests in `tests/bound_lambda_types.rs`: the later local (whose value is an expression, not a literal); a lambda typed that way is still checked with the type; later locals that disagree; a local bound again to another type; a call in a nested block reading a local bound before it; a local bound inside the call's nested block, which is not guessed; and a lambda not waited past a binding its body reads.
- Seen failing before the fix: with the checker changes reversed (`git apply -R`), four of the new tests failed. They were the later local, the lambda checked with that type, the local bound again, and the nested block. The other three are controls that hold either way.
- `cargo test -p corvid-driver --lib native_ability`: 65 passed, 1 failed. The new `a_lambda_bound_without_a_type_is_native_when_a_later_name_fixes_it` passes. The failure is `a_lambda_bound_without_a_type_is_refused_saying_what_to_write`, which fails on `main` since #1355 and which #1358 changes.
- `cargo test -p corvid-driver --test builtin_methods_e2e --test keyword_free_lambdas`: 25 and 6 passed. These include `lambda_capture_is_snapshot_but_cells_share`, which a waiting lambda must not break.
- `cargo test -p corvid-repl --lib`: 38 passed.
- `cargo test -p corvid-codegen-cl --test parity a_lambda_bound_without_its_type_reads_a_name_bound_before_its_call`: passed. It runs on the interpreter and as a built binary, with two lambdas, each called with names bound after it. With the checker change reversed it fails, at the harness's compile step (`parity.rs:468`), because native code refuses the lambda.

## Not tested

- The full workspace suite and the other parity suites (CI runs them, with `full-ci`). macOS and Windows.
- How the order of diagnostics changes when a lambda waits. Its warnings (the `fn` spelling, for example) are reported where it is checked. No test holds their order.

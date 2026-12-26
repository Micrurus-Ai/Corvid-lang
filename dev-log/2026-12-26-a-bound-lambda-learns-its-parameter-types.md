# A bound lambda learns its parameter types from more of its uses

Market-readiness item 525, found with 475 (#1363). A lambda bound to a name with no types written left its parameter unknown when a call's argument was itself a call, `loud(greeting())`, so native code refused the program by name. The item lists four shapes and says to widen one at a time, starting with a call argument's checked return type. This slice is that first shape.

## What changed

- **An argument that calls an `agent` or a `calc` gives its declared answer** (`checker/lambda_check.rs`, `type_known_before_checking`). The type comes from `call_type_known_without_its_arguments` in `checker/call.rs`, which is the same code `check_call` uses for the call's type: `check_agent_call` now ends in the new `agent_answer_type` (declared answer, grounded and tainted by its effect row), and a `calc` gives `type_ref_to_type` of its declared answer, as `check_fn_call` does. There is no second reading of a declaration's answer.
- Resolving the declared answer again says nothing: the errors and warnings it might add are dropped, as `record_signature_types` does, because the declaration's own check says them.
- "Every call agrees" is unchanged; anything not certain stays `Unknown`, and native code still refuses it by name, saying the type to write.

## Decisions

- **Only `agent` and `calc`.** Their answer does not depend on the call's arguments, so it is known before the arguments are checked. A prompt's answer does (a tainted argument taints it, `prompt_answer_type`), and a tool's call reads its arguments' types too, so neither is read here; reading them would need the arguments checked first, which is the lambda waiting, a larger change. Imported functions, constructors and method calls are not read yet either. Each stays a parameter of unknown type, so native code refuses it by name.
- **The call's arguments are not looked at.** No generics exist on `agent` or `calc` declarations (`AgentDecl`, `FnDecl`), so the answer is the same whatever is passed.
- **The refusal test in `native_ability.rs` now uses a sum**, `loud(mark + "a")`, which is still not inferred. Its old argument, `loud(greeting())`, is native now, held by the new `a_lambda_bound_without_a_type_is_native_when_a_call_answer_fixes_it`.

## Three tiers

- Backend: a lambda handed the answer of an agent is typed, so a built server runs it natively.
- Interface: nothing yet; a page does not bind lambdas this way.
- AI: an agent's answer that its effect row grounds or taints keeps that in the lambda's parameter type, so provenance is not laundered through a lambda.

## Still open on item 525

- A name bound inside the same nested block as the call.
- Something other than plain bindings between the lambda and its first use.
- A lambda whose body reads a name bound again before its first use.
- Other call arguments: prompts, tools, operations, imported functions, constructors, method calls, and other expressions such as a sum.

## Tested

- `cargo test -p corvid-types --lib`: 754 passed. Five new tests in `tests/bound_lambda_types.rs`: a `calc` call, an `agent` call, a lambda typed from a call still checked with that type, a call answer and a literal that disagree, and a prompt call that is not guessed. With the new arm turned off, the first three fail; the other two are controls.
- `cargo test -p corvid-driver --lib native_ability`: 76 passed. The new native test fails with the arm turned off and passes with it; the refusal test passes with its new argument.
- `cargo test -p corvid-codegen-cl --test parity function_values`: 32 passed. The new `a_lambda_bound_without_its_type_reads_what_a_call_answers` runs one program on the interpreter and as a built binary, with a `calc` and an `agent` answer; with the arm turned off it fails, because native code refuses the lambda.
- `cargo test -p corvid-driver --lib error_reference`: 6 passed (no snapshot change). `cargo test -p corvid-repl --lib`: 38 passed. `cargo test -p corvid-driver --test builtin_methods_e2e --test keyword_free_lambdas`: 25 and 6 passed.

## Not tested

- That dropping the diagnostics of the second resolve matters: no test makes resolving a declared answer say something the resolver has not already refused.
- The full workspace suite, macOS and Windows; CI runs them under `full-ci`.

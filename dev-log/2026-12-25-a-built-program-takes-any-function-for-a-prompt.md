# A built program takes any function for a prompt

Readiness item 334, from [its proposal](../docs/proposals/a-built-program-takes-any-function-for-a-prompt.md). Slice 2 of function-calling prompts in native code took a function only by its name or as a lambda written in the call, because it read the parameter names from the call's argument.

## What changed

- **Code generation records each function value's parameter names by its code.** `callback::create`, where every lambda and every named function used as a value is made, records the code it writes with the names: a lambda's as written, a declaration's as declared. Once every function is compiled, `prompt_functions::define_names_table` writes them into one table private to the module.
- **A prompt's function row carries the schemas, not the names**, and a pointer to that table. The runtime reads the names by the value's first word, its code, and finishes the definition.
- **One definition builder.** `corvid_runtime::prompt_functions::definition` describes a function to the model. The interpreter's own copy is gone; both engines call it.
- **A value with no row is refused, never named for it.** The prompt fails with "a function given for `<name>` has no parameter names to show the model". Code generation writes a row for every value it makes, so only a bug reaches this.
- The refusal for a function not passed by name or as a lambda is gone.

## Found

- Passing an agent's function parameter on to a prompt is refused by the checker on both engines (E0748): a function type cannot yet say its value does nothing outside itself. The proposal's first example used that; the test passes functions held in locals instead. This is the checker's existing rule, not a native gap.

## Tested

- `a_function_held_in_a_local_runs_alike_on_both_engines`: a named function and a typed lambda, each held in a local, are given to a prompt; both engines give the same answer and the same model calls, and the definitions name `sku` and the lambda's own `x` and `y`. Before the change the build refused this program.
- `a_function_held_in_a_local_given_to_a_prompt_is_native` replaces the test that held the old refusal; the refusal test now holds one native code still makes (a function shown in the prompt's text).
- The two existing both-engines tests, `corvid-runtime --lib` (1071), `corvid-driver --lib`, `corvid-vm`, `corvid-codegen-cl`, `cargo check --workspace --all-targets`.

## Not tested

- The four retyped-local tests from #1364 fail on this branch because `main` carries #1368's rule; #1379 fixes them. They failed the same way before this change.
- A function held in a field or a list: the table covers any value code generation makes, but no test passes one.

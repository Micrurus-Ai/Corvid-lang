# 2026-12-03: The REPL keeps lists, records and options of functions that call declarations (RC-2)

**What changed.** A list, record or option of lambdas built at the prompt is now kept for later turns, even when the functions call a tool, prompt or agent. Examples: `both = [fn (name: String) -> greet(name), fn (name: String) -> greet(name) + "!"]` and `handlers = Handlers(fn (name: String) -> greet(name), 2)`. Before, it was refused: "it calls `greet`".

**How.**
- **The whole right side is carried, not each function alone.** The binding's right side is carried as its source, as a single lambda already was. Each later turn builds it again, so that turn's effect, approval and cost checks see every call inside its lambdas.
- **Building it again does nothing else.** `carried_function::builds_only` accepts only lambdas, literals, list, option and record literals and record constructors. So rebuilding makes the same value and calls nothing.
- **Captures.** `carried_function::captured_in` gathers every value any of its functions read; each becomes a hidden turn parameter, as before.
- **Still refused, by name:** a list made by a call, or one holding a function read from another local.

**Considered:** carrying each function item on its own with its index and rebuilding the value from them, as the roadmap first described. Carrying the whole right side does the same with the existing machinery, keeps the value's shape exact, and adds no second way to rebuild a value.

**Refactor first.** `lib.rs` failed the file responsibility rubric, so three pure moves came before the change, one commit each:
- the function-carrying code to `carried_source.rs`;
- output formatting to `display.rs`;
- the history file's location to `history.rs`.

**Found and filed:** calling a function straight out of a list or record (`fs[0]("ada")`, `handlers.welcome("ada")`) passes `corvid check` and then fails at run time with "call to `<indirect>` did not resolve". Lowering gives such a call no kind. It is on the roadmap with the stronger fix: a call kind for any function-valued callee, through every tier.

**Tests:**
- `functions_in_a_list_an_option_or_a_record_built_at_the_prompt_are_carried`
- `functions_in_a_carried_list_keep_the_values_they_captured`
- `a_list_of_functions_made_by_a_call_is_not_kept`

They replace the test that expected the old refusal. All 41 REPL tests pass.

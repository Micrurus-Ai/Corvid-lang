# Asking a field's rule runs as native code and on a built server

2026-12-28. Readiness 697, slice 3 of [ask a rule before storing](../docs/proposals/ask-a-rule-before-storing.md): native code and the built server. Slices 1, 2 and 4 were Desktop's (#1495). `Type.field.check(value)` now runs on both engines, held by tests that run one program on each.

## What changed

- **The answer.** `Type.field.check(value)` lowers to one runtime call, `corvid_rule_check` (`ffi_bridge/rule_check_exports.rs`). Compiled code passes the value, the JSON plan of the record that declares the field and the field's name. The runtime finds the field and its rule in the plan. A built-in rule is asked by `corvid_public_json::rule_breach`, which the interpreter's `refinement_breach_of` now calls too, so both engines read a rule, and show a refused value, by one function. A calc rule runs through the program's compiled entry (`rule_entries::admits`), under its budget. When the rule refuses, the runtime writes the four texts of a `Refused` in `refused_fields()` order, and compiled code builds the record and the `Err` (`lowering/expr/rule_check.rs`). Otherwise the answer is `Ok(value)`, with the value's reference counted as a method's borrowed operand.
- **`Refused` is a record in native code**, rewritten before lowering as `TextChunk` and `JsonError` are (`refused_record.rs`), from `corvid_public_json::refused_decl()`. Every record mechanism applies: field reads, printing, JSON, equality.
- **A built server answers a returned refusal as `corvid serve` does.** The runner asks `ReturnedErrorStatus::refused_input`, the one place both servers ask, and prints the refused input's body. Its returned-error line carries ` refused` after the status (`RETURNED_REFUSAL_MARK`), so the server answers `400` and draws a posted form again holding what was typed, and does not show it as an error the action returned. A route takes `sent` by `corvid serve`'s rule: a posted form, else the body, else the query.
- **The log names the `check`.** Compiled code names the field (`corvid_rule_breached_at`) just before a stop on the rule of a field `check` can ask. While the run serves a request, the stop's line ends with `corvid_ast::ask_the_rule_first`. Which fields count is one rule, `corvid_ir::rule_can_be_asked`, lifted from `corvid serve`'s `rule_to_ask_first`, which now calls it.
- **The refusal of `check` in native code is gone**, with its two tests. What is left is a narrower refusal by name: a field of a record that holds a value native code cannot write as JSON, since the runtime reads the rule from that record's plan.

## Decisions

- **Through the runtime, not inline.** `hold_refinement` holds a built-in rule inline and stops through a handler. `check` needs the refused value shown as JSON, the rule as written and the sentence for a person, all of which the interpreter already makes in `corvid-public-json`. One runtime call reuses them; an inline check would have been a second reading of every rule.
- **A mark on the existing line, not a new line.** The approval runner already passes every line that starts with the returned-error prefix, so a suffix needs no change there.
- **The hint only while serving.** `corvid run` on the interpreter stops with the sentence alone; a native run from the command line does too, so the two engines' stops stay identical.

## Found on the way

- **A list built in a `match` arm was not compiled.** Desktop's both-servers program has `Err(scored) -> [named, scored]`, which native code refused. A list literal takes its items as a record built with named fields takes its values, so `result_match::operand_supported` now takes one. Parity test `nested_match::a_list_built_in_an_arm_matches_as_the_interpreter_does`, which the old code refused. A map built in an arm is still refused by name; the driver's test now holds that wording.
- **The entry's JSON check missed `Refused`.** `entry.rs` asks before the rewrite whether an entry's answer has a JSON form, so `Type::Refused` is counted as one there, as `TextChunk` is.
- A dead-code warning for `standard_tools` in `corvid-driver` is on `main` already; not from this change.

## Tested

On macOS:

- `a_rule_is_asked_alike_on_both_engines` (new): one program, run with `--target interp` and `--target native`, the whole output compared. It covers a built-in rule on text, a list, a `Decimal` and an `Option`, a calc rule with the author's words, `?`, and a table's rule asked inside its own file from an agent another file imports, beside an imported public type. Native code refused the program before this change.
- `a_rule_is_asked_alike_on_both_servers`: 4 passed. The comparison Desktop wrote is no longer ignored and passes: each answer whole, JSON and form, a browser's form drawn again, several refusals, and the `500`. Two tests are new: a route that returns a refusal, and the built server's log line.
- Parity `nested_match`: 5 passed.
- Probes, interpreter against built binary, identical: an entry agent returning `Result<Int, Refused>`, a `Float` field with a calc rule, a `Decimal` range, an `Option<String>` with `None`.
- Crate tests: see the final report of this slice's pull request for the counts.

## Not tested

- Windows.
- A held action (one waiting for approval) that returns a refusal after it is approved. Its answer reaches the reviewer through `approval_decisions`, which both servers share, so it should read the same on each; no test runs it.
- The full workspace.

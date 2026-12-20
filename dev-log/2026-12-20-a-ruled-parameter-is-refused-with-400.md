# A rule on an action's own parameter is refused with `400`

Readiness item 236. This entry is `corvid serve`'s half and the shared code both servers read a parameter with. The built server's half is in the same pull request, written by the session that owns native code, with its own entry (`2026-12-20-a-built-server-refuses-a-ruled-parameter-with-400.md`) and one test that sends every case to both servers and compares the answers whole.

**What was wrong.** `action tip(copies: Int where between(1, 9), note: String)` sent `{"copies": 30, "note": "x"}` answered `500` with `{"error": "handler_failed", "detail": "the request handler failed; the server log has the details"}`, as JSON and as a form. An assistant's `tools/call` was a tool error with that same body, and `corvid act` printed ``error: [0..129] `copies` is 30, outside `between(1, 9)`, in this call to `tip` ``. An action's parameters were decoded by their types alone, and the check where a call starts stopped the value. Nothing wrong ran, but a caller was told the server failed and was given no entry to correct. A rule on a field of a record the action takes answered `400`.

**What.** A parameter is read holding its rule.

- `corvid_public_json::decode_parameter_every_refusal`, the one reader both servers read one of an action's several parameters with, takes the parameter's rule. A value that read as its type is held to it, and a refused one is handed back to the builder and refused.
- The check is the one a record's field has. `refinement_violation_in` kept its calc handling and its field label, and the comparison of a built-in rule with a value moved, unchanged, into `rule_refuses(path, ty, refinement, raw)`. `parameter_refinement_violation(ty, rule, raw)` calls it for a parameter. One comparison, one sentence, one `rule` text.
- `ActionEndpoint` carries each parameter's rule (`rules`, beside `params`), read from the action's lowered parameters, and passes it to the reader for JSON.
- Text (a form and `corvid act`'s flags): the block that held a record's field to its rule after reading it from text is now `request_text::refused_by_rule`, which a record's field and a parameter both call, each with its own check.
- `400` with the body a refused parameter already had: `error` (`invalid_input`, or `invalid_form` for a form), `parameter`, and `refused` entries whose `rule` is the rule as written (`between(1, 9)`) and whose `message` is the field's sentence. A test compares each entry with the entry a record's field of the same name and rule gets.

The check where a call starts is unchanged: a Corvid caller still meets it.

**Decided.**

- **The reader's signature changed, and no second reader was added.** A reader without the rule would stay callable and a caller could forget the rule. Every caller now says which rule it passes.
- **The rule sits beside `params`, not inside it.** `corvid_runtime::refused_form::FormInput::Parameters` borrows `params` as `(name, type)` pairs, and a built server builds that value too, in native code's files. Changing the pairs would change those files. This leaves a gap, filed as item 237: a form brought back for an action's own parameters is drawn without the rule's `min` and `max`.
- **A parameter's entry has the label made from its name.** A parameter has no `shown as`.
- **Three tiers.** The interface gets its form back with the sentence beside the field. The backend answers a status that says whose mistake it was. An assistant gets the entry, with the rule and the value it sent, and can correct the call. All from the one `where` on the parameter.

**In native code's files: one line.** `crates/corvid-runtime/src/ffi_bridge/typed_json.rs:336` passes `None` for the new rule argument, so a built server behaves as before. Tried by hand: a built server answers the same call `500 handler_failed`, as JSON and as a form. What its half needs: the route table carries no rule for an action's parameter today (`RunnerAction.params` in `crates/corvid-codegen-cl/src/route_runner.rs` is `(name, text shape)`, read as `TextParam` in `action_endpoint_exports.rs`). It needs the rule there, from the lowered parameter's `refinement`, passed to `native_parameter_from_json_every_refusal` for JSON and to `parameter_refinement_violation` for a form's text.

**Other callers of the same code.** A job that names an action (`corvid jobs enqueue --task`) and a durable run read the input through the same function, so a value outside a parameter's rule is refused as an input there too. Not tested here.

**Checked and not changed.**

- OpenAPI and the contract already publish a parameter's rule (`minimum`, `maximum`, lengths) and a `400` for every action.
- No script in `scripts/` and no page script expects `500` or `handler_failed` from an action's input. `page_forms/action-forms.js` shows a refused call's `detail`, which this answer has.
- When this half was written no both-servers test called an action with a ruled parameter, so none went red. The native half adds `a_ruled_parameter_is_refused_alike_on_both_servers.rs`: 21 calls, JSON and form, compared whole.

**Release notes.** For 0.2.7, under what was fixed: a value outside the rule on an action's own parameter is answered `400` with the `refused` list, where it was `500 handler_failed`.

**Tested.** Each new test was seen to fail first, with status `500` (the assistant's with `handler_failed` in its tool error, `corvid act` with the old line).

- `corvid-public-json` unit tests, 56 passed: `a_parameter_is_read_holding_its_rule_as_a_records_field_is` holds the reader for `between` on an `Int` and a `Decimal`, `len_between` on text and a list, and `not_blank`, against the field's refusal, and that nothing built is kept.
- `serve_actions`: JSON, a form (and the page a browser gets back) and an assistant's call, for each rule, with whole entries; an action whose one parameter is of a plain type; a value of the wrong type and a parameter left out.
- `act_command`: a flag and `--json`.
- `cargo check --workspace --all-targets`: clean.
- Unit tests of `corvid-public-json`, `corvid-vm`, `corvid-runtime` and `corvid-cli`: 1708 passed, 2 skipped.
- `serve_actions`, `serve_refusals_in_words`, `serve_calc_rules`, `serve_a_range_on_a_decimal`, `act_command`, `act_remote`, `serve_failure_pages`, `serve_smoke`: 89 passed.
- `native_routes`, `native_route_calc_rules`, `a_refused_entry_names_its_field_alike_on_both_servers`: 31 passed.

**Not tested.** A built server with a ruled parameter (its half is not built; no assertion on it was added). A job and a durable run with a ruled parameter. Windows and macOS. Postgres.

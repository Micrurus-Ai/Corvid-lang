# A refused entry names its field as the form does

Slice 2 of [One shape for a refused input](../docs/proposals/one-shape-for-a-refused-input.md), the `label` key of section (c), the last of the entry's keys. Market readiness item 225, a further part done.

**For the 0.2.7 release notes:** every entry of a refusal's `refused` list has a new key, `label`: what a page calls the field, its `shown as` or else the label a form draws from its name. A key is added; none is removed or renamed.

## Why

A page of the developer's own could not name a refused field as Corvid's form names it without its own table of field names, and `message` had to carry the name in some refusals and not in others. With the label in a key of its own, a later slice can take the name out of every `message`.

## The decision

The proposal's section (c): "What a page calls the field: its `shown as`, or else the label `form_for` draws from its name (`seats` is `Seats`). For a value nested in a list or a record, the label of the field at the end of the path." And "Seven keys, all present except `value`", so `label` is always written.

- **The label is threaded at construction**, as agreed between the two sessions, by whoever holds the field:
  - The JSON decoder holds it where it refuses a record's field, and names the refusal there (`JsonDecodeError::in_field`, `IrField::shown_label`). A record names its own fields first; what is left unnamed inside a field (an item of a list, a record sent as the wrong kind of thing) takes the label of the field that holds it. That is "the field at the end of the path".
  - A calc rule's refusal carries it in `RefusedByRule.label`, set by the engine that ran the rule.
  - Request text carries it as an argument of `Refused::text_as_said` and `Refused::text_by_rule`.
- **`None` means "no `shown as` in hand", and the entry still has a label**: `Refused::label` makes it from the name at the end of the path with `label_of_path`, the function the pages already use. So an entry is never without one, and a field with no `shown as` reads the same whoever built the refusal.
- **A field's built-in rule names the field itself.** `refinement_violation_in` is the shared check both servers call for a form's or a query's field, and it holds the field, so the refusal it returns is already named. `text_by_rule` uses that when its caller passes no label. One place, and it needs nothing from either server.
- **A key the type does not declare** is named from the key (`stray_key` is "Stray key"): no field is declared, and that is the label a form would draw for a field of that name.
- **The whole of a part of the request** (a body that is not an object) names no field: the label is empty text, not a missing key.
- **`readable_label` moved, it was not copied.** It lived in `corvid-runtime`, above `corvid-public-json`. The file moved as it is to `corvid-ir`, beside `IrField`, in a commit of its own; `corvid-runtime::readable_label` re-exports both functions.

## Both servers, one pull request

This pull request carries `corvid serve`'s half and the shared half. In the built server's own code (`corvid-runtime/src/ffi_bridge/`) it makes only the edit that compiles: `label: None` in the two `RefusedByRule` literals in `decoded_rules.rs`, and `None` as the new argument of `text_as_said` (inside `text_refused`) and of `text_by_rule` in `route_runner_exports.rs`. The built server's session replaces each `None` with the field's `shown as`.

Until then a built server answers every label from the field's name. It differs from `corvid serve` only where a field has a `shown as` and the refusal is a calc rule's or a text field's type or missing-field refusal. A JSON body's refusals and a text field's built-in rule are already right on both, because the shared code names them.

## A second copy of my own, removed

The change that added `value` put a `holds_secret` in `corvid-public-json/src/plan.rs`. `corvid_ir::holds_secret` already existed with the same signature, and is the more careful one (an imported record that kept its module identity counts as able to hold a `Secret`). The decoder now calls that one, and the copy is gone, in a commit of its own. I had searched `corvid-public-json` and `corvid-types` for the check and not `corvid-ir`.

## Three tiers

- **Backend:** the type already says what a page calls each field; the refusal now passes it on.
- **Interface:** a page of the developer's own shows `label` beside `message` and matches Corvid's form. Corvid's returned form is unchanged in this slice.
- **Assistant:** the label is the field's description in the tool's schema, which the assistant already has. Nothing new is shown to it.

## Stability

"Fields may be added." Nothing is removed or renamed. A caller that compares a whole entry for equality sees the new key; the learnings entry says so.

## Tests

New. The change and its tests were written together; I then turned off the two lines that set and write the label, saw both new unit tests fail, and turned them back on.

- `refused_input::tests::an_entry_names_its_field_as_a_page_does`: for every `Sent`, eighteen refusals: a `shown as` from each way of holding the field, the label from the name where none is in hand, a nested path, an item of a list, an action's parameter, and the whole part.
- `decode::tests::a_refusal_is_named_as_a_page_names_its_field`: a real decode of a record with labelled and unlabelled fields, a nested record, lists and an undeclared key.
- `corvid-cli/tests/serve_refusals_in_words.rs`: `a_refused_entry_names_its_field_as_the_form_does`, a new test with a program of its own, on `corvid serve`: a form, a query and a JSON body; a wrong kind, a built-in rule, a calc rule and a missing field.

Existing tests changed, each only to add the new key to an expected value, to assert it, or to pass the new argument:

- `corvid-public-json/src/refused_input.rs`: the literal bodies of `shapes()` gain `"label"`; every call of `text_as_said` and `text_by_rule` in its tests passes `None`; the sample `RefusedByRule` has `label: None`.
- `corvid-public-json/src/calc_rule_answers.rs`: `a_refusal_names_the_field_the_rule_and_the_authors_words`, and its sample `RefusedByRule`.
- `corvid-public-json/src/decode/tests.rs`: `every_refused_field_is_reported_and_nothing_built_is_kept`, two entries.
- `corvid-vm/src/public_json/tests.rs`: `option_field_rejects_the_internal_envelope` and `refinements_are_enforced_at_their_path` compare a whole decoder error, and expect its label.
- `corvid-abi/src/openapi.rs`: `a_refused_entrys_schema_types_each_key_as_it_is_written` expects `label` as text and required.
- `corvid-tour-catalog/src/recorded_session.rs`: the recorded `400` of the opening example.
- `corvid-cli/tests/serve_refusals_in_words.rs`: `a_refused_value_is_described_in_words` asserts one label; `serve()` now starts a program it is handed.

The both-servers tests (`native_routes.rs`, `native_route_calc_rules.rs`) are not edited. With the built server's half not yet filled in, both pass, 30 of 30: no program in either file has a `shown as`, so the two servers answer the same labels there. The both-servers proof of `label` therefore has to come with the built server's commit, from a program that has one.

Ran on this pull request's own commits, in WSL:

- `cargo check --workspace --all-targets`: passed, no warning.
- `cargo nextest run -p corvid-public-json -p corvid-vm -p corvid-abi -p corvid-runtime -p corvid-tour-catalog --lib`: 1372 passed, 2 skipped. `-p corvid-ir --lib`, where the label function landed: 50 passed.
- `corvid-cli`: `serve_calc_rules`, `serve_refusals_in_words`, `serve_public_json`, `serve_actions`, `serve_failure_pages`, `serve_smoke`, `act_command`, `act_remote`, `readme_example_runs`, `the_opening_example_runs_as_recorded`: 89 passed. `native_routes`, `native_route_calc_rules`: 30 passed.
- `cargo nextest run -p corvid-abi --tests`: 202 passed.

Not run here: `built_server_*`, the other `corvid-cli` test files and the unit tests inside `corvid-cli`. No browser was driven: no page changed. The two commits before the change (the move, and the one check for a `Secret`) were tested together with it, not each on its own tree, beyond the unit tests of `corvid-public-json` and `corvid-ir` that ran after them.

## Found

- No check script (`scripts/*.py`) and no page script (`crates/corvid-cli/src/serve_cmd/*.js`; there is no `std/*.js`) reads a refused entry's keys or compares one exactly. I searched them for `refused`, the four `invalid_` codes, `expected` and `detail`.
- `corvid-runtime/src/browser_forms.rs` draws a field's label with its own `label ... unwrap_or_else(|| readable_label(field))`. `IrField::shown_label` is now that rule as one function; the form does not hold an `IrField` at that line, so it is not moved onto it here.
- The moved file's opening comment says it lives where it does "because every Corvid server makes these pages, and a built server does not carry the interpreter". That was written about the runtime and is still true of `corvid-ir`, which every server links, so it is left as it moved.

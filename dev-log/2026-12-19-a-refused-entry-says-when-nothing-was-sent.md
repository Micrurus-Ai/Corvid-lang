# A refused entry says when nothing was sent there

Slice 2 of [One shape for a refused input](../docs/proposals/one-shape-for-a-refused-input.md), the `missing` key of section (c). Market readiness item 225, a further part done.

**For the 0.2.7 release notes:** every entry of a refusal's `refused` list has a new key, `missing`: `true` when nothing was sent there, `false` otherwise. A key is added; none is removed or renamed.

## Why

A caller could tell a field left out from a value sent and refused only by comparing `found` with the word `nothing`, or `message` with `is required`. Both are words for a person, which the stability page lets us reword. A caller needs a key.

## The decision

- **Always present, `true` or `false`.** The proposal's section (c): "Seven keys, all present except `value`", and its example shows `"missing": false`. So it is never left out.
- **Written in one place, from what the refusal already holds.** `Refused::missing()` in `corvid-public-json/src/refused_input.rs`, and `Refused::entry` writes it. Neither server passes anything new, and no file of the built server changed.
- **It is decided by the kind of refusal, not by the word `nothing`.** `true` for a decoder's refusal whose `found` begins `no value` (the test `message` and `found` already used), for request text with nothing under a required name, and for a text refusal that carries no text. `false` for a rule of the program's own, which only runs on a value. Text that reads `nothing` was sent, so it is `false`; a test holds that.
- **The OpenAPI schema says boolean.** `corvid-abi/src/openapi.rs` projected every key of an entry as `{"type": "string"}`. With a boolean in the entry that would have published a wrong schema, so it now takes each key's type from the sample answer it already builds. A test holds it and was seen to fail first.

## Three tiers

- **Backend:** the decoder already knew; the answer says it in a key.
- **Interface:** a page of the developer's own can show "Fill this in" for a missing field and the rule's message for a wrong one without reading sentences. Corvid's own returned form is unchanged.
- **Assistant:** a tool call told `missing: true` knows to add an argument, not to correct one. Nothing new is shown to it: it says only whether the caller itself sent a value.

## Stability

"Fields may be added." Nothing is removed or renamed; `found` and `message` are as they were. A caller that compares a whole entry for equality sees the new key; the learnings entry says so.

## Tests

New, each seen to fail before its change:

- `an_entry_says_when_nothing_was_sent_there` in `refused_input.rs`: for every `Sent`, five ways of sending nothing give `true` with `found` `nothing`, and seven refusals of a value that was sent give `false`.
- `a_refused_entrys_schema_types_each_key_as_it_is_written` in `corvid-abi/src/openapi.rs`.

Existing tests changed, each only to add the new key to an expected value or to assert it:

- `corvid-public-json/src/refused_input.rs`: the thirteen literal bodies of `shapes()`.
- `corvid-public-json/src/calc_rule_answers.rs`: `a_refusal_names_the_field_the_rule_and_the_authors_words`.
- `corvid-public-json/src/decode/tests.rs`: `every_refused_field_is_reported_and_nothing_built_is_kept`, two entries.
- `corvid-tour-catalog/src/recorded_session.rs`: the recorded `400` of the opening example.
- `corvid-cli/tests/serve_refusals_in_words.rs`: `a_refused_value_is_described_in_words` asserts `false` for a refused form field, and sends one more form, with the customer left out, to assert `true`.
- `corvid-cli/tests/native_routes.rs` (shared with the built server's session): one assertion added, on the built server's answer to a form with one field left out and one refused. Nothing else in the file changed.

Ran on the final tree, in WSL:

- `cargo check --workspace --all-targets`: passed, no warning.
- `cargo nextest run -p corvid-public-json -p corvid-vm -p corvid-abi -p corvid-runtime -p corvid-tour-catalog --lib`: 1367 passed, 2 skipped.
- `corvid-cli`: `serve_calc_rules`, `serve_refusals_in_words`, `serve_public_json`, `serve_actions`, `serve_failure_pages`, `serve_smoke`, `act_command`, `act_remote`, `readme_example_runs`, `the_opening_example_runs_as_recorded`: 85 passed. `native_routes`, `native_route_calc_rules`: 30 passed.
- `cargo nextest run -p corvid-abi --tests`, because the entry's schema changed: 202 passed.

Not run here: `built_server_*`, the other `corvid-cli` test files and the unit tests inside `corvid-cli`. The pull request's full suite runs them. No browser was driven: no page changed.

## Found

- OpenAPI's entry schema called every key a string. Fixed here, as above.

## Still open in slice 2

`value` and `label` on an entry, each its own pull request; a `refused` list on the whole-request refusals that have none; one shared reading of a record from text.

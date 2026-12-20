# A refused entry carries the value that was sent

Slice 2 of [One shape for a refused input](../docs/proposals/one-shape-for-a-refused-input.md), the `value` key of section (c). Market readiness item 225, a further part done.

**For the 0.2.7 release notes:** an entry of a refusal's `refused` list has a new key, `value`: what was sent there, as JSON. It is left out when nothing was sent, when the value is or can hold a `Secret`, when it is longer than 200 characters of JSON, and for a key the type does not declare. A key is added; none is removed or renamed, and `found` is as it was.

## Why

`found` has three encodings (JSON text, the text as typed, the kind of thing sent), and any one of them written into the same key would change it under someone. The proposal adds a key with one meaning beside it: the thing sent, not a description of it.

## Where it is written

Both servers answer the same entry from one place, and neither server's own code changed.

- **The decoder carries it.** `JsonDecodeError` has a new field, `value`, set through a builder method, `of_value`, as `by_rule` sets the rule; `JsonDecodeError::new` is unchanged. The decoder sets it in one place: `Decoder::decode` now wraps the reading of a value, and a refusal of that very value (its path is the path being read) is given the JSON that was sent. So every way a value is refused carries it, with no edit at each place a refusal is made. A field's `where` rule is checked after its value decodes, so that one site, and a variant's, hand the refusal the same JSON.
- **`Refused` holds it** (`value: Option<Value>`), set by each constructor from what it is given: `from_decoder` from the decoder's error; `by_own_rule` from the rule's `found`, which is already the value's public JSON text on both servers; `text_by_rule` and `text_as_said` from the text that was typed.
- **`Refused::entry` writes it**, through `Refused::value_shown`, which applies the two rules that are about the answer and not the value: nothing for an entry that is `missing`, and nothing longer than `LONGEST_VALUE_SHOWN` (200) characters of JSON.

## Decisions

Each is also in the backend guide, where a caller reads it.

1. **`value` is carried only where the type at that place holds no `Secret`.** The decoder never quoted a `Secret`, but a refused record or list could hold one inside it, and sending the whole value back would send the secret back. `holds_secret(type, declarations)` in `plan.rs` says whether a type is a `Secret`, names one in its arguments (`Type::mentions_secret`, the existing check), or reaches a record or variant with such a field (`reachable_types`, the existing walk). Where it is true the refusal carries nothing. So a record with a `Secret` field sent as the wrong kind of thing has no `value`, and a field beside the `Secret` refused on its own has one. This is stricter than the proposal's "when the field is a `Secret`", on purpose.
2. **A rule's refusal whose `found` is the redaction marker has no `value`.** A calc rule's `found` is the value's public JSON text with `<redacted>` at every `Secret`, made by each server its own way. The shared code parses `value` back from it, so neither server passes anything new. A `Secret` field refused on its own is then exactly the marker, and is left out. The cost: text that is exactly `<redacted>` is left out too. A record with a `Secret` inside keeps the marker in that place, as `found` already showed it. The marker is the one constant: `REDACTED_SECRET` moved from `corvid-runtime` down to `corvid-public-json`, in a commit of its own, and `corvid-runtime` re-exports it.
3. **A list in a form or a query refused as a whole carries the decoded items.** Both servers hand the field's rule the JSON the texts were read into, so the refusal carries that: `[1, 2, 3]` for a list of `Int`, not the texts typed. One refused text is always the text as typed. Getting the texts for a list would mean each server passing them in, which is an edit in the built server's own code; the decoded items need none.
4. **A key the type does not declare carries nothing.** No type says what it holds, and a misspelled `pasword` is a plausible thing to send. Not in the proposal; the safe reading of it.
5. **`null` sent for a required field is a value.** The entry has `"value": null` and `"missing": false`.
6. **`Refused::text` and `Refused::by_decoder`, which build from typed parts, carry nothing unless told** (`of_value`). `text`'s text may be a measure ("a list of 3 items"), which is not a value.
7. **The check without declarations.** `refinement_violation_in` is a public function both servers call for form and query fields, and it sees no declarations. It carries the value when the field's type names no `Secret` and the value holds no object or list inside it; the decoder, which sees declarations, carries the rest. A form's or a query's field is text or a list of texts, so it is always carried.

## The published schema

`corvid-abi/src/openapi.rs` projects an entry's schema from a sample answer and writes `additionalProperties: false`. A sample with no value would have published a schema that forbids the new key. The sample now carries a value, and the schema has `value` as any JSON and not required. The key's name is one constant, `refused_input::VALUE_KEY`. The test was seen to fail first.

## Three tiers

- **Backend:** the decoder had the JSON in hand and described it in words; now it also hands it on.
- **Interface:** a page of the developer's own can put what was typed back in the field. Corvid's returned form already does that from the posted form.
- **Assistant:** a refused tool call reads the argument it sent, as it sent it, and corrects it. It learns nothing it did not send, and never a `Secret`.

## Stability

"Fields may be added." Nothing is removed or renamed. A caller that compares a whole entry for equality sees the new key; the learnings entry says so.

## Tests

New, each seen to fail with the writing switched off (the change and its tests were written together, so I turned off the two lines that carry and write the value, ran them, and turned them back on):

- `refused_input::tests::an_entry_carries_the_value_that_was_sent`: for every `Sent`, eleven refusals that carry a value and nine that leave it out, with the 200 and 201 character edges.
- `decode::tests::a_refusal_carries_what_was_sent_but_never_a_secret`: a real decode of a record that holds a record with a `Secret`; asserts which refusals carry what, and that the secret's text is nowhere in the error.
- `openapi::tests::a_refused_entrys_schema_types_each_key_as_it_is_written` (extended; seen to fail first).

Existing tests changed, each only to add the new key to an expected value or to assert it:

- `corvid-public-json/src/refused_input.rs`: the literal bodies of `shapes()` gain `"value"` in the entries that carry one, and three of its sample refusals are given the value they would carry; `what_both_servers_build_a_refusal_with_answers_the_same_bytes` gives its list sample its items; `a_sentence_about_request_text_is_read_back_as_what_it_is` expects the text read back to carry its value.
- `corvid-public-json/src/calc_rule_answers.rs`: `a_refusal_names_the_field_the_rule_and_the_authors_words`.
- `corvid-vm/src/public_json/tests.rs`: `option_field_rejects_the_internal_envelope` and `refinements_are_enforced_at_their_path` compare a whole decoder error, and expect the value it now carries.
- `corvid-public-json/src/decode/tests.rs`: `every_refused_field_is_reported_and_nothing_built_is_kept`, one entry.
- `corvid-tour-catalog/src/recorded_session.rs`: the recorded `400` of the opening example.
- `corvid-cli/tests/serve_refusals_in_words.rs`: `a_refused_value_is_described_in_words` asserts the value of a form field, a missing field (none), a query list and a JSON text, and sends one more JSON body to assert a number.
- `corvid-cli/tests/native_routes.rs` (shared with the built server's session): three assertions added on the built server's answers, for a form, a query list and a JSON body. Nothing else in the file changed.

Ran on the final tree, in WSL:

- `cargo check --workspace --all-targets`: passed, no warning.
- `cargo nextest run -p corvid-public-json -p corvid-vm -p corvid-abi -p corvid-runtime -p corvid-tour-catalog --lib`: 1370 passed, 2 skipped.
- `corvid-cli`: `serve_calc_rules`, `serve_refusals_in_words`, `serve_public_json`, `serve_actions`, `serve_failure_pages`, `serve_smoke`, `act_command`, `act_remote`, `readme_example_runs`, `the_opening_example_runs_as_recorded`: 88 passed. `native_routes`, `native_route_calc_rules`: 30 passed.
- `cargo nextest run -p corvid-abi --tests`, because the entry's schema changed: 202 passed.

Not run here: `built_server_*`, the other `corvid-cli` test files and the unit tests inside `corvid-cli`. The pull request's full suite runs them. No browser was driven: no page changed. No test here sends a `Secret` to a built server; the rule is the decoder's, which both servers run, and the decoder's own test holds it.

## Found and not fixed

- `corvid-runtime-core/src/approval_card.rs` writes the literal `"<redacted>"` and does not use the constant. I did not check whether that crate can depend on `corvid-public-json`; noted here, not changed.
- A value refused inside a `Map` is carried by the same rule; no test of this change sends one.
- A refusal the decoder places at a key of an envelope it reads by hand carries no value: `variant` and `fields` of a choice written as an object, `tag` of a `Result`. A plain choice sent as a bare name does carry it. The decoder has the JSON at those keys, so this can be widened; it is on item 225's remaining work for the entry.

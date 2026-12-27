# A refused parameter is named where a client looks

Readiness 677, and the part of 225 about the keys beside the `refused` list. The design is in [A refusal has one shape beside its list](../docs/proposals/a-refusal-has-one-shape.md).

## What was wrong

The guide says the keys beside a refused input's `refused` list describe its first entry. Read from `corvid serve` on `main` before the change, with an action for each case:

- `{"id":"two"}` to `cancel_order(id: Int)` answered `"parameter":"id","path":""` beside an entry whose `path` is `id`. A value inside one of several parameters answered `"path":"quantity"` beside the entry `line.quantity`.
- A `calc` rule of the program's own had `field`, `rule` and `message` beside the list and no `path`; a rule with no `else` had no `message`.
- A form's or a query's text refused by a built-in rule had no keys beside the list at all.
- The OpenAPI document described the keys of a built-in rule's refusal only, and its schema allows no other key, so a `calc` rule's refusal was sent with keys the document did not allow.

A built server answered the same: both servers write the body with one function.

## What changed

- `RefusedInput::to_json` (`crates/corvid-public-json/src/refused_input.rs`) writes `path`, `rule` and `message` beside the list whenever a value is named, by copying them from the first entry it has just written. They are named in one constant, `BESIDE_THE_LIST`.
- The older keys keep their values and their conditions: `expected` and `found` for the decoder, `parameter` for one of an action's several, `field` for a rule of the program's own. They are named in `OLDER_KEYS`.
- The OpenAPI schema for a refused input is projected from one sample of each kind of refusal, so it describes every key any of them writes.
- No `error` code changed. The guide now has the table of when each is used.
- No file of the built server's own changed.

## Decisions

- **Three keys, not the whole entry.** `path`, `rule` and `message` are the keys that were beside the list for some kind of refusal already and mean one thing in an entry. `in`, `label`, `missing` and `value` stay in the entry.
- **`found` is not made equal.** Beside the list it is the decoder's words, and for a field left out they differ from the entry's (`no value (the field is missing)` beside `nothing`). Making them equal would change a value a caller may read for nothing it needs.
- **`path` under a parameter is the place in what was sent** (`line.quantity`), as the entry has it, not only the empty case the testers reported. A caller that looks `path` up in what it sent finds it. This is the one value that had another value before; it is in the release record, old beside new.
- **Both `error` codes stay.** Changing what a caller keys on is the owner's to approve, in the earlier proposal's last slice.
- **The earlier proposal said the top would not repeat the first entry.** Its two reasons were that `message` and `found` meant something else at the top. `message` has meant one thing since its third slice; `found` is left alone. The new proposal records the change and leaves the retirement of the keys as it was.

## Tests that held the old values, and were changed

- `serve_actions.rs`, the expected bodies of `a_ruled_parameter_refuses_json_with_the_entry_a_records_field_gets` and of the form beside it: `"path": ""` is `"path": "copies"`, with `rule` and `message`; the form's body gains the three keys.
- `serve_calc_rules.rs` and `native_route_calc_rules.rs`: no `path` beside a rule's refusal is now the first entry's `path`; no `message` for a rule with no `else` is now `This value is not accepted.`; "no `rule` beside the decoder's refusal" is now "no `field`".
- `corvid-public-json`: the table of every shape's bytes, and three tests of `calc_rule_answers`.
- The README's refused request, which `readme_example_runs` compares with what the server answers.

## Tested

All on Linux (WSL), from this branch.

- **Seen failing first.** The new and changed unit tests were run against the old writer, with only the two new constants added to it: 6 failed, among them the new `the_keys_beside_the_list_are_the_first_entrys_however_it_was_refused`. The seventeen requests of the proposal's table were sent to `corvid serve` built from `main` before the change, and again after it; both sets of answers are in the proposal and the release record.
- `corvid-public-json --lib`: 99 passed. `corvid-abi --lib`: 143 passed, with the new `a_refusals_schema_describes_every_key_any_refusal_writes`.
- `a_refusal_says_one_sentence_on_both_servers` (3 passed): each of its requests, with a new one for a parameter of the wrong type, is sent to `corvid serve` and to a built server; the answers are compared whole, and `path`, `rule` and `message` beside the list are held to the first entry's, with the same set of keys for every request.
- `serve_public_json` (5 passed): `input_refusals_match_the_advertised_response` now also sends a parameter of the wrong type and a `calc` rule's refusal to a route and to an action, and validates each answer against the served OpenAPI document. The `calc` rule's answers did not fit the old schema.
- Also passed: `serve_actions` (25), `serve_calc_rules` (9), `native_route_calc_rules` (1), `native_routes` (29), `readme_example_runs` (3), `serve_refusals_in_words` (3), `serve_activity` (5), `serve_a_rule_on_an_optional_field` (4), `a_refused_entry_names_its_field_alike_on_both_servers` (1), `a_refused_number_is_reported_as_sent_on_both_servers` (1), `a_built_in_rule_says_the_authors_words_on_both_servers` (1), `a_forms_own_check_says_the_rules_words` (1), `a_live_page_holds_an_optional_field` (1), `a_built_server_serves_its_openapi_document` (1), `generated_python_client` (1), `docs_drift_gate` (1), `messages_name_no_internal_tasks` (5), the runtime's `browser_answers` and `refused_form` unit tests (23), `python_sdk_round_trip` (3).
- `cargo check --workspace --tests`: clean.

## Not tested

- The rest of the test suite, locally. The pull request carries the `full-ci` label so CI runs it.
- Windows and macOS. Nothing here depends on the platform.
- The first run of the larger set of tests ran nothing: the script was not started as a login shell and found no `cargo`. It was run again and the results above are from that run.
- The page scripts and the Python scripts under `scripts/` were read, not run: none reads a key beside the list.

## Found on the way

- **Fixed here:** the OpenAPI document did not describe a `calc` rule's refusal, and its schema refused the keys that were sent.
- **Fixed here:** `serve_actions.rs` held the empty `path` in an expected body, so the wrong value was a tested one.
- **Not fixed, for the list:** a refusal of the whole request, of a key that is no parameter, and of a value in a route's path has no `refused` list and so no `path` beside it, though `detail` names the key (`` `extra`: This is not a field… ``, `` `row`: Write a whole number. ``). Item 225 already names this. The activity feed's own query (`serve_cmd/activity_log.rs`) writes its `invalid_query` body by hand, with no list, outside the one writer.
- **Not fixed, for the list:** the generated TypeScript and Python clients give a refused input back untyped; slice 5 of the earlier proposal.
- **To check outside this repository:** the website may show the README's refused request, whose body is now longer.

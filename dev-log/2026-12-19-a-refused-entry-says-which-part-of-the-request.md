# A refused entry says which part of the request its value was sent in

The first piece of slice 2 of [One shape for a refused input](../docs/proposals/one-shape-for-a-refused-input.md). Market readiness item 225, part done.

**For the 0.2.7 release notes:** every entry of a refusal's `refused` list has a new key, `in`, whose value is `path`, `query` or `body`. A key is added; none is removed or renamed.

## Why

A route can read a path, a query and a body in one request. A caller told that `id` was refused could not tell which `id`. The proposal's answer is one key on the entry, named as OpenAPI names the same thing.

## The decision

- **The key is `in`, and its values are `path`, `query` and `body`.** The proposal's words, section (a) and the table of (c). A form is a body.
- **It is written in one place**, `Refused::entry` in `corvid-public-json`, from the `Sent` every refused value already carries. `corvid serve` and a built server both write an entry there, so both gain the key from the one change, and neither server's own code changes.
- **`Sent` has eight values and `in` has three.** `Sent::part()` is the one mapping: a route's form, an action's JSON, one of an action's several parameters and an action's form are all `body`.
- **A flag of `corvid act` is `body`.** A flag is an action's input, which travels as the body of the call when `corvid act` sends it to a server. `corvid act` prints its entries and does not show the key.

- **`path` is a value no answer writes yet.** A value in a route's own path is refused as `{"error": "invalid_path_param", "detail"}` with no list, on both servers. The mapping has the word so that the entry is right the day that refusal gets a list, which is the "a `refused` list on every refused input" part of this slice. The guide and the learnings entry say `query` or `body` and say why `path` is not seen.

## Three tiers

- **Backend:** it already knew where each value was read from (`Sent`); the answer now says it.
- **Interface:** a page of the developer's own that reads the JSON can put a message on the right field when a query and a body share a name. Corvid's own returned form is unchanged: it reads `path` and `message`.
- **Assistant:** a tool call's refused argument says `body`, which is what a tool call sends. Nothing new is shown to an assistant: the key says where the caller itself put the value.

## What changed

- `corvid-public-json/src/refused_input.rs`: `Sent::part()`, and `Refused::entry` writes `in` from `self.sent`. No other function writes an entry (the older builders went in [the removal](2026-12-19-remove-the-refused-input-builders-nothing-calls.md)), and no caller passes a stand-in `Sent`: `corvid serve` and the built server each pass where the value was read.
- No file of the built server changed. It writes entries through `Refused::entry`.
- The published OpenAPI schema of a refusal gains `in` among an entry's keys with no change to `openapi.rs`: it projects the keys of a sample refusal.
- Docs: the backend guide's example and table of an entry's keys, the field-rules reference, the README's example answer, and the recorded answer of the opening example (`corvid-tour-catalog/src/recorded_session.rs`).

## Stability

Read against [what may change](../docs/stability.md): "fields may be added". Nothing is removed or renamed. A caller that compares a whole entry for equality sees the new key; the learnings entry says so.

## Found

- `Sent::Flag` has no part of a request of its own. See the decision above.
- A refused path value has no `refused` list, so `in: path` cannot be seen yet. It is the next part of this slice and is on item 225.

## Tests

New, and seen to fail before the change (`left: Null, right: "path"`): `an_entry_says_which_part_of_the_request_its_value_was_sent_in` in `refused_input.rs`. It holds `in` for each of the eight `Sent` values, for every kind of refusal, and for a value a rule refused beside the decoder's.

Existing tests changed, each only to add the new key to an expected value or to assert it:

- `corvid-public-json/src/refused_input.rs`: the thirteen literal bodies of `shapes()` gain `"in"` in each entry (`query` in the two query shapes, `body` in the rest).
- `corvid-public-json/src/calc_rule_answers.rs`: `a_refusal_names_the_field_the_rule_and_the_authors_words`.
- `corvid-public-json/src/decode/tests.rs`: `every_refused_field_is_reported_and_nothing_built_is_kept`, two entries.
- `corvid-tour-catalog/src/recorded_session.rs`: the recorded `400` of the opening example, which `the_opening_example_runs_as_recorded` compares with a running server.
- `corvid-cli/tests/serve_refusals_in_words.rs`: `a_refused_value_is_described_in_words` asserts `in` for a form (`body`), a query (`query`) and a JSON body (`body`) on `corvid serve`.
- `corvid-cli/tests/native_routes.rs` (shared with the built server's session): four assertions of `in` added on the built server's answers, for a route's form, query and JSON body and for an action's parameters. Nothing else in the file changed. The same tests already compare each built answer with `corvid serve`'s, byte for byte.

Ran on the final tree, in WSL:

- `cargo check --workspace --all-targets`: passed, no warning.
- `cargo nextest run -p corvid-public-json -p corvid-vm -p corvid-abi -p corvid-runtime -p corvid-tour-catalog -p corvid-browser --lib`: 1366 passed, 2 skipped.
- `cargo nextest run -p corvid-cli` for `serve_calc_rules`, `serve_refusals_in_words`, `serve_public_json`, `serve_actions`, `serve_failure_pages`, `serve_smoke`, `act_command`, `act_remote`, `readme_example_runs`, `the_opening_example_runs_as_recorded`, `native_routes`, `native_route_calc_rules`: 114 passed.

Not run here: `built_server_*`, the other `corvid-cli` test files, the generated-client round trips in `corvid-abi/tests`, and the unit tests inside `corvid-cli`. The pull request's full suite runs them. No browser was driven: no page changed.

## What is still to come in slice 2

`label`, `value` and `missing` on an entry, a `refused` list on the few whole-request refusals that have none, and one shared reading of a record from text. Item 225 stays open.

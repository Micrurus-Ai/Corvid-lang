# One writer for a refused input

Slice 1 of [One shape for a refused input](../docs/proposals/one-shape-for-a-refused-input.md), the `corvid serve` half. A refactor: no answer changes by one byte.

## Why

A refused input was written by many functions, each building JSON its own way: the decoder's entry in `error.rs`, a calc rule's in `calc_rule_answers.rs`, request text's in `request_text.rs`, an action's several parameters in `action_calls.rs`, and a second set of keys patched over the first when a rule of the program's own came first. The proposal's later slices change what an entry holds and what a sentence says, and each of those would have had to be made in every one of these places. Now there is one type, and one function that writes it.

## What moved

`crates/corvid-public-json/src/refused_input.rs` is new. It holds `Refused` (one refused value), `RefusedInput` (the whole answer), `Sent` (where a value was sent), `WhichRules`, and `error_code`, the one copy of the table of today's `error` codes. `RefusedInput::to_json` writes the body and `Refused::entry` an entry of its list.

Today's answers differ by how a value arrived and by which kind of rule refused it, so the type carries those differences for now: the `error` code, `Sent`, and in `RefusedBy` the five things a refusal is said as today. That is what the later slices take out.

Commit by commit:

1. The type, `error_code` and its tests. `AlsoRefused`'s merge became one loop over entries of any kind, so the same loop places typed entries (`add_to_input`) and JSON ones (`add_to`).
2. The decoder's refusal: `JsonDecodeError::entry` (and so `refused_json`), and in `action_input_refusals` `invalid_body`, `refused_under`, `whole_input_refused_every`, `not_an_object`, `unknown_parameter`.
3. A calc rule's refusal: `RefusedByRule::entry` and `sentence`, `rules_refused`.
4. Request text: `request_text::refused_text_entry` (and so `refused_rule_entry`); `field_texts` takes the sentence for a missing field from the function that recognises it.
5. `corvid serve` reading text: `corvid-cli/src/request_text.rs` lost `TextRefused`; `Refusals`, `field_refused` and `record_from_values` make `Refused` values and a `RefusedInput`. `text_input` and `decode_text_input` in `action_calls.rs`, the two text answers in `serve_cmd/run_route.rs`, the form answer in `serve_cmd/actions.rs` and the lines `act_cmd.rs` prints follow.
6. `corvid serve` reading JSON: `json_input`, `decode_json_input` and `rule_refusal` in `action_calls.rs`; `holding_rules`, `refused_values` and `invalid_body` in `serve_cmd/plain_answers.rs`; `run_route.rs` takes each code from `error_code`.

### Wrappers kept for a built server's callers

A built server (`corvid-runtime/src/ffi_bridge/`) and OpenAPI (`corvid-abi/src/openapi.rs`) call the old functions, and those files were not touched. Each function below keeps its signature and now builds the typed value and calls `to_json` or `entry`:

| Kept, unchanged signature | Now calls |
| --- | --- |
| `JsonDecodeError::refused_json` | `refused_input::entry_of` for each refusal |
| `action_input_refusals::invalid_body` | `body_refused(..).to_json()` |
| `action_input_refusals::refused_under` | `parameter_refusals(..)`, each `Refused::entry` |
| `action_input_refusals::whole_input_refused_every` | `whole_input_refusal(..).to_json()` |
| `action_input_refusals::not_an_object` | `input_not_an_object().to_json()` |
| `action_input_refusals::unknown_parameter` | `no_such_parameter(..).to_json()` |
| `calc_rule_answers::RefusedByRule::entry` | `refused_input::entry_of` |
| `calc_rule_answers::RefusedByRule::sentence` | `refused_input::own_rule_sentence` |
| `calc_rule_answers::rules_refused` | `rules_refused_input(error, Sent::Body, ..)`, then `to_json` |
| `calc_rule_answers::AlsoRefused::add_to` | the shared merge loop, over JSON entries |
| `request_text::refused_text_entry`, `refused_rule_entry` | `refused_input::text_refusal`, then `entry_of` |

Four functions take or patch a JSON value a caller hands them, so they could not become wrappers over a typed value, and stay exactly as they were until the built server moves onto the type: `action_input_refusals::parameter_refused` and `whole_input_refused`, and `calc_rule_answers::RefusedByRule::describe_as_first` and `AlsoRefused::add_to_answer`. `corvid serve` no longer calls any of the four. `calc_rule_answers::rules_not_checked` also stays: a rule that could not be run is the server's failure and not a refused input.

`rules_refused` does not say where the values were sent, so its wrapper passes `Sent::Body`. Nothing written for a rule's refusal depends on it today. It will matter in slice 2, when an entry gains `in`; by then the built server calls `rules_refused_input` with the real value.

## Decisions

- **`Sent` has eight values, not the proposal's three parts.** The proposal's `Part` (path, query, body) is what an entry will say in `in`. Today's `error` code needs more: an action's whole input answers differently from one of several parameters, and a flag's sentence says `flag`. One enum carries both for now, and `error_code(Sent, WhichRules)` is the only place the difference is read.
- **`WhichRules::BuiltIn` means the decoder refused anything at all.** In the mixed case the code is the decoder's even when a rule of the program's own is the first entry, so the question the table asks is "did anything fail to read", not "what refused the first value".
- **Request text is still read back from a sentence in one place.** `urlencoded_value` and `field_texts` return a sentence, and `Refused::text_as_said` reads it back as nothing sent, a problem after the field's name, or a sentence of its own. That is the reading `refused_text_entry` did before, moved to the one place. The field's own `where` refusal no longer goes through it: it is built from typed parts. Slice 3 removes the reading.
- **The labelled sentence of a form stays where it is.** `corvid_runtime::refused_form::labelled_sentence` takes a JSON entry; it is handed `Refused::entry()` and its result is kept with `RefusedInput::said`.

## What differs from the plan below

- The merge loop of `AlsoRefused` moved in the first commit, not the third: the table test needs the typed merge to hold the mixed shapes.
- `rules_not_checked` was planned as a wrapper and was left alone, for the reason above.
- Two inline unit tests in `crates/corvid-cli/src/serve_cmd.rs` pass `Sent::Query` where they passed `"query"`, because `urlencoded_record` takes where the text was sent. Neither asserts a shape. No other existing test changed.

## Found and not fixed

- `Refused::sentence` for a text field and `browser_answers`' readers still agree only by the exact text of a sentence. That is the proposal's slice 3.
- `corvid act` passes flags and gets `invalid_form` for a rule's refusal, a code that is never sent anywhere. It is in the table as it is.

## Tested

On the final tree, in WSL:

- `cargo nextest run -p corvid-public-json -p corvid-vm -p corvid-runtime -p corvid-abi --lib`: 1349 passed, 2 skipped.
- `cargo nextest run -p corvid-cli --bins` (the unit tests inside the command): 450 of 451 passed in the first run, which I cut short myself while its last test was running; that test and eight beside it were then run again and passed.
- `cargo check --workspace --all-targets` passed on the trees of commits 5 and 6 and on the final tree, with no warning.
- The tests of `corvid-public-json` ran and passed on each of commits 1 to 4.

Four new tests in `refused_input.rs` are the proof for the type: `to_json` against thirteen bodies written out literally; the builders a built server still calls against the same thirteen; every row of `error_code`; and a sentence about request text read back as the typed refusal it is.

## Not tested

- **The `corvid serve` and `corvid act` test files were not run here** (`serve_calc_rules`, `serve_refusals_in_words`, `serve_public_json`, `serve_actions`, `serve_failure_pages`, `serve_smoke`, `act_command`, `act_remote`, and the others that read a refusal). They are the tests that hold a served answer's bytes, so until they pass this change is proved for the type and its wrappers and not yet for the server. The build machine had 6.3 GB free when they were due, and building them would have taken it under the 6 GB this machine's sessions stop at. The pull request's full suite runs them.
- The tests that build a server (`native_routes`, `native_route_calc_rules`, `built_server_*`) were not run here either; the pull request's full suite runs them.
- `cargo check --workspace --all-targets` was not run on the trees of commits 1 to 4 one by one. Each of those changes only `corvid-public-json` and keeps every signature; the crate's own tests ran on each, and the workspace check ran on commit 5, which holds the same `corvid-public-json`.
- The thirteen literal bodies were written from the code and the existing tests, then held against the old builders by the second test at the first commit, before any builder became a wrapper. They were not captured from a running server.

## Slice 1 plan

Written before any code moved.

**The type** (`crates/corvid-public-json/src/refused_input.rs`):

- `Sent`: where a value was sent. `Path`, `Query`, `Body`, `Form`, `ActionJson` (one record that is an action's whole input), `ActionParameter` (one of an action's several parameters, as JSON), `ActionForm`, `Flag` (`corvid act`).
- `WhichRules`: `BuiltIn` (the decoder refused at least one value, by its type or a built-in rule) or `OnlyOwn` (only rules of the program's own refused).
- `error_code(Sent, WhichRules) -> &'static str`: today's `error` for each pair, the one copy of the table.
- `Refused { path, under, sent, by }`: one refused value. `under` is the action parameter the value sits in, when it is one of several. `by` is a `RefusedBy`:
  - `Decoder { expected, found, rule }`: what the JSON decoder refused, by type or built-in rule.
  - `OwnRule { slot, name, words, found }`: what a calc rule refused.
  - `MissingText { rule }`: request text with nothing under a required name.
  - `Text { problem, text, rule }`: request text that is not a value of its type or rule.
  - `TextAsSaid { sentence, text, rule }`: request text refused in a sentence that names the field itself (a name given twice).
- `RefusedInput`: the whole answer: today's `error`, the entries in reading order, and what the keys beside the list say: the first entry in the style of its kind, the first entry with a sentence of the form's own for `detail`, or a sentence about the whole request. `to_json` writes the body.

Today's shapes differ by how the value arrived and which kind of rule refused it, so in this slice the type carries those differences (`error`, `Sent`, the kind in `RefusedBy`). Later slices remove them.

**The order of the moves**, one commit each:

1. The type, `error_code`, and the table test holding `to_json` to today's bytes and to what the builders before it answer. Nothing calls it yet.
2. The decoder's refusal: `JsonDecodeError::entry` and `refused_json` (`error.rs`); `action_input_refusals::invalid_body`, `refused_under`, `whole_input_refused_every`, `not_an_object`, `unknown_parameter`.
3. A calc rule's refusal: `RefusedByRule::entry` and `sentence`, `rules_refused`, `rules_not_checked`; `AlsoRefused` places typed entries by the same loop that places JSON ones.
4. Request text: `request_text::refused_text_entry` and `refused_rule_entry`.
5. `corvid serve` reading text: `corvid-cli/src/request_text.rs` (`TextRefused`, `Refusals`, `field_refused`, `record_from_values`), with `text_input` in `action_calls.rs`, the two places `run_route.rs` answers a refused query or form, and `act_cmd.rs` reading entries.
6. `corvid serve` reading JSON: `action_calls.rs` (`json_input`, `decode_json_input`, `decode_text_input`, `rule_refusal`), `serve_cmd/plain_answers.rs` (`holding_rules`, `refused_values`, `invalid_body`), and `run_route.rs` taking each `error` from `error_code`.

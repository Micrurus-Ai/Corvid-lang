# Remove the refused-input builders nothing calls

A removal. No answer changes.

## Why

[One writer for a refused input](2026-12-19-one-writer-for-a-refused-input.md) kept every older builder as a wrapper so a built server's callers went on compiling. The built server has since moved onto the type ([its entry](2026-12-19-built-server-refused-input-one-writer.md)), so the wrappers have no caller. Left in, each is a second way to write an entry, and the next slice (an entry says which part of the request its value was sent in) would have had to give every one of them a `Sent` it does not have.

## What went

Each was searched for across the workspace, tests included.

| Removed | Its last callers |
| --- | --- |
| `action_input_refusals::whole_input_refused`, `whole_input_refused_every`, `refused_under`, `unknown_parameter` | this crate's own tests |
| `action_input_refusals::invalid_body`, `not_an_object`, `parameter_refused` | `corvid-abi/src/openapi.rs`, which projects the refusal's schema from a sample answer. It now builds the sample from the typed refusal (`parameter_refusals`, `input_not_an_object`); the keys it projects are the same. |
| `calc_rule_answers::rules_refused`, `RefusedByRule::describe_as_first`, `RefusedByRule::sentence`, `RefusedByRule::entry`, `AlsoRefused::add_to`, `AlsoRefused::add_to_answer` | this crate's tests, and for `entry` and `add_to` also `corvid-vm`: see below |
| `request_text::refused_text_entry`, `refused_rule_entry` | this crate's own tests |
| `JsonDecodeError::refused_json` (and its private `entry`) | the decoder's tests and one test in `corvid-vm` |
| `corvid_vm::RuleRefusal::entry`, `RulesRefused::refused_json` | `corvid-vm`'s own tests. They were the only callers of `RefusedByRule::entry`. |
| `refused_input::entry_of` | the wrappers above. `Refused::entry` writes the entry itself now. |

Nothing on the list was kept.

## What the tests of the removed functions became

A test that held behaviour still in use was moved onto the typed call, not dropped:

- `calc_rule_answers`' five tests now build a `RefusedInput` and merge with `add_to_input`. Two assertions went with the JSON they were about: that an answer which is not an object is left alone, and that a stray top-level `message` is taken out. A typed refusal cannot be either.
- `refused_input`'s "the builders before this type answer the same bytes" became "what both servers build a refusal with answers the same bytes": the same literal bodies, held against `body_refused`, `whole_input_refusal`, `parameter_refusals`, `rules_refused_input`, `input_not_an_object` and request text.
- The decoder's test of its entries, and `corvid-vm`'s three, read the same values from `Refused`.

## One addition

`request_text::refused_rule_entry` held one rule worth keeping: a list refused as a whole is found as what the rule measured ("a list of 3 items"), never as its first item. `corvid serve` and the built server had each copied those three lines when they moved onto the type. The rule is now `Refused::text_by_rule(sent, name, raw, &error)`, with the test that held it. `corvid serve` calls it. The built server's copy (`corvid-runtime/src/ffi_bridge/route_runner_exports.rs`, in `text_record_leaving_rules`) is in another session's area and is left for it to move.

## Tested

On the final tree, in WSL:

- `cargo check --workspace --all-targets`: passed, no warning.
- `cargo nextest run -p corvid-public-json -p corvid-vm -p corvid-abi --lib`: 493 passed.
- `cargo nextest run -p corvid-cli --test serve_calc_rules --test serve_refusals_in_words --test serve_public_json --test serve_actions --test serve_failure_pages --test serve_smoke --test act_command --test act_remote`: 81 passed.

## Not tested

The tests that build a server (`native_routes`, `native_route_calc_rules`, `built_server_*`) and the unit tests of `corvid-runtime` and of `corvid-cli` itself were not run here. No file of the built server changed. The pull request's full suite runs them.

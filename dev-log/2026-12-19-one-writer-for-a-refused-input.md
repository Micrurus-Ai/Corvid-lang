# One writer for a refused input

Slice 1 of [One shape for a refused input](../docs/proposals/one-shape-for-a-refused-input.md), the `corvid serve` half. A refactor: no answer changes by one byte.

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

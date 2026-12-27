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

RESULTS

## Not tested

NOT_TESTED

## Found on the way

FOUND

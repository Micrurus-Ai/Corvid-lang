# A value a rule of the program's own refuses is listed like any other

**Date:** 2026-12-17. Readiness item 166 (#905), slice 1 of [One answer for every refused value](../docs/proposals/one-answer-for-every-refused-value.md).

## What was wrong

A value its type refused (`minutes: 500` where `between(1, 120)`) already came back with a `refused` list: every refused field, each `{path, message, found, rule}`. A value refused by a `calc` rule of the program's own (`link: String where web_address else "..."`) did not:

- its answer had no `refused` list, so a program reading refusals still handled two shapes;
- it named the field by the type that declares it (`Order.sku`), never where the value was sent (`sku`, `orders[1].sku`, `order.pairs`);
- it stopped at the first refused value, so a form with two such fields came back saying "one thing to fix", marked one, and refused the other on the next try.

## What was built

- **The rule check reports every refusal, at its place.** `hold_decoded_every` (corvid-vm, `interp/calc_rules.rs`) walks a decoded value as before and keeps each `RuleRefused` with its path, up to `MOST_REFUSED` (50), past which it stops running rules. A rule that cannot run still ends the check: that is the server's failure, not the sender's.
- **One way to name a place.** The walk names a field with the decoder's own `push_path_key` (made public in corvid-public-json), a list item `[i]`, a variant's field `fields[i]`, a result's `ok`/`err`, a map entry by its key: what the decoder writes for the same place. `a_rule_and_the_decoder_name_a_field_alike` holds the two together.
- **`RulesRefused`** is what `decode_holding_rules` and `decode_all_holding_rules` now return: the first refusal, as it has always been reported, and every refusal. `decode_all_holding_rules` takes where each value sits (an action's parameter names, or nothing for its one record).
- **`rule_refusal`** (corvid-cli, `action_calls.rs`), the one place a rule's refusal is worded, keeps `field`, `rule` and `message` about the first and adds `refused`, one entry per refused value in the shape the decoder's entries have. A route's body, form and query, an action's JSON and form input, and `corvid act` all answer from it.
- **The form comes back with every field marked.** It already read `refused` when present (#800), so it now marks each field a rule refused. A message that begins with a capital letter is the author's own sentence and is shown as written; before, the page would have added a full stop to "Use the format SKU-123456".
- **Docs.** The backend guide's section on a refused body now shows the `refused` list and what each key of an entry is; the field rules reference says a refusal lists every value.

Only additions: every key a refusal has today stays, with its meaning (the stability page's rule for additions). No page script reads these shapes; `serve_cmd/*.js` and `scripts/` were searched.

Runs on the interpreter; native refuses calc rules by name, as today. `corvid build` already refuses a program with a `calc` rule of its own, naming it, so nothing is degraded: when native code runs such rules, its refusals join the list through the same entry shape.

## Tested

On Ubuntu 24.04 (WSL2), Rust 1.100.1:

- `serve_calc_rules.rs::every_value_a_rule_refuses_is_listed_where_it_was_sent`, a real server: a route's body with two refused fields, a refused field inside a list, an action's parameter, and a form posted by a browser that comes back "Place: two things to fix" with both fields marked. Before the change, the same requests sent to a server built from `main` answered with no `refused` key, `field: "Order.sku"` for every one, and a form page that said "one thing to fix" and marked only `sku`.
- `corvid-vm` `calc_rules` 6, including `every_value_a_rule_refuses_is_reported_where_it_was_sent` and `a_rule_and_the_decoder_name_a_field_alike`.
- `corvid-runtime` `browser_answers` 15, including the author's sentence kept as written.
- `serve_calc_rules.rs` 7: every earlier test unchanged and passing, which is the proof that every key read before is still there.
- The backend guide's example is the answer a real server gave to that body.

## Found

- The decoder stops at the first list item with a refused value: `{"lines": [bad, bad]}` lists the first item's fields only. The proposal asks for every field; this is the decoder's list loop (`decode.rs`, `Type::List`), left for its own change.

## Not tested

- A built server: it refuses calc rules, as above.
- A `calc` rule on a field whose value is also of the wrong kind in the same request: the decoder refuses the wrong kind first and the rules are not reached, as before (proposal point 3, rules run on the fields that decoded, is still open).
- A field renamed with `@json(key:)` sent as a form: the path is the JSON key, which is what a form's field is named for a record; not tried.

# Every refused value is listed, a rule of the program's own included

An outside tester of 0.2.6-beta.1 sent a form with three bad values:
`title="   "` (`not_blank`), `day="14 May"` (a calc rule of the program's
own) and `places=0` (`between`). The answer's `refused` list named
`title` and `places` and left out `day`. The person fixed two fields,
sent the form again, and was then told about the third. The reference
says the list names every value a rule refused.

## What was wrong

A decoder cannot run a calc, so it passes a calc-ruled field over when
its caller promises to run the rules on the decoded value
(`leaving_calc_rules_to_the_caller`). The interpreter's
`decode_holding_rules` and `decode_all_holding_rules` kept that promise
only for a decode that succeeded. When any other value failed the decode
there was no decoded value to walk, the function returned the decoder's
error at once, and the rules never ran on the values that had decoded.
A route's JSON body, form and query and an action's input all read
through these two functions, so all had the gap.

## What changed

- `corvid-public-json`: while a caller has promised to run the rules,
  each calc-ruled value the decoder passes over is listed: its path as
  the decoder names it, the record or variant that declares the field,
  the field, the value as public JSON, and how many values the decode had
  refused when it read this one. The list is kept per decode, handed to
  the caller by `leaving_calc_rules_and_listing_them`, and holds at most
  `MOST_REFUSED` values.
- `corvid-vm`: when the decode fails, the rule of each listed value is
  run on that value alone, with the budget and on the kind of thread the
  walk of a decoded value uses. What the rules refuse comes back beside
  the decoder's error (`Undecoded`), and one function, `AlsoRefused::add_to`,
  puts an entry for each into the answer's `refused` list where the order
  of reading puts it. That merge lives in `corvid-public-json`
  (`calc_rule_answers`), keyed on JSON entries alone, so a built server,
  which cannot call the interpreter, calls the same one. A decode that
  succeeds runs exactly as before.
- `corvid-cli`: the route answers (`invalid_body`, `invalid_form`,
  `invalid_query`) and the action answers (JSON and text) add those
  entries. A record that is one parameter of several has its values
  listed under the parameter's name.
- The first refusal is unchanged: `detail`, `path`, `expected`, `found`,
  `parameter` and the status are what they were. The list stays capped at
  `MOST_REFUSED`.
- A value the decoder itself refuses (a wrong kind, a broken built-in
  rule) is never run through a calc rule: it did not decode, so it was
  never passed over.

Decided along the way:

- A form's value is now given to the rule check in its public JSON form,
  as a JSON body's is. The built-in rules read `Int`, `String` and `List`
  values, which are written the same in both forms, so their answers do
  not change; an `Option` is written differently, and the listed value
  has to read back as the field's type.
- A listed value that does not read back as its type, or a rule that
  cannot be run, is the server's failure (`500 rule_not_checked`), as it
  is for a value that decoded. It is not skipped silently.
- An existing test asserted the wrong answer for a form
  (`sku=bad&pairs=many` listed `pairs` alone, with a comment explaining
  why). It now asserts both.

## Found and not changed

- Only the first `MOST_REFUSED` calc-ruled values of a request that does
  not decode are kept for the rules. A request with more than fifty such
  values before a refused one can still leave a rule's refusal out of
  that answer; the next answer names it. The limit bounds how much of a
  hostile request is copied.
- A built server has the same gap, since #1002 merged while this was
  being built: its route runner runs the rules on a value that decoded
  (`corvid-runtime/src/ffi_bridge/decoded_rules.rs`, `hold_route_value`
  and `hold_action_inputs`) and answers a refused decode before any rule
  runs. That file belongs to another session, so it is not changed here.
  It is filed on the backend roadmap with what the fix needs: the list
  and `refinement_violation_in` are in `corvid-public-json`, which the
  runtime links. Until then the two servers answer this one kind of
  request differently: `corvid serve` names every refused value, a built
  server names those the decoder refused.
- The interpreter's own JSON form (`json_to_value`, used for tools and
  models) passes a calc-ruled value over without listing it. Nothing
  that answers a request reads through it.

## Tested

- `corvid-public-json`, the library's tests: 35 passed, with a new one
  for the list (kept per decode, nested decodes apart, the limit).
- `corvid-vm`, the calc rule tests: 8 passed, two new: a value the
  decoder refuses does not hide what a rule refuses (order, a wrong kind
  listed once, a record inside a list), and the list's limit.
- `corvid-cli`, `serve_calc_rules`: 8 passed against a real server. The
  new test sends the tester's three values as a route's JSON body, a
  route's form, an action's JSON input, an action's form and a record
  beside another parameter, and checks each `path`. Without the fix the
  new test and the corrected form test fail; see the pull request for the
  runs.
- `corvid-public-json`, the merge into the `refused` list: one new test
  of its order, an answer with no list, and the limit.
- `corvid-cli`, `native_route_calc_rules`: passed, once. After `main` was
  merged in, it failed on one request, `{"sku":"sku 1","pairs":"two"}`,
  which it held equal on both servers: `corvid serve` now lists `sku`
  and `pairs`, the built server `pairs`. That request was moved out of
  the list of equal answers and asserted as the one known difference,
  pointing at the roadmap item.
- `cargo check --workspace --all-targets`: clean.

## Not tested

- The rest of the workspace's tests after the last merge of `main` and
  the move of the merge: CI runs them.
- A built server answering the tester's request in full: it still has
  the gap.
- `corvid act` with flags and a query string with a rule's refusal
  beside a built-in one: they read through the functions the form tests
  cover, and have no test of their own for this case.
- A browser showing the form with all three messages: the page is drawn
  from the same `refused` list, and no browser was driven.

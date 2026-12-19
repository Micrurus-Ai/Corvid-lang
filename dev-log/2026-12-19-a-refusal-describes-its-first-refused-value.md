# A refusal's own keys describe the first value in its list

An outside tester sent a form with `name=Bo&date=&seats=`, where `date`
is held by a calc rule of the program's own and `seats` is an `Int`. The
answer's `refused` list named `date` first and `seats` second, and its
`detail` was `Seats: "" is not a whole number.` The backend guide and the
proposal "One answer for every refused value" both say the keys outside
the list describe the first entry.

## Why

Since #1013 and #1015 a value a calc rule refuses is put into the
`refused` list of a request that did not decode, at its place in the
order of reading. Only the list was changed. The keys outside it were
still the decoder's own first refusal, so when a calc rule's refusal came
first in the list they described a later entry. Both servers did this
alike, so the test that compares them passed.

Before, `{"sku":"nope","pairs":"two"}` sent to a route whose `Order` has
`sku: String where valid_sku else "Use the format SKU-123456"` and
`pairs: Int`:

```json
{
  "error": "invalid_body",
  "path": "pairs",
  "expected": "Int",
  "found": "a string",
  "detail": "at `pairs`: expected Int, found a string",
  "refused": [
    { "path": "sku", "message": "Use the format SKU-123456", "found": "\"nope\"", "rule": "valid_sku" },
    { "path": "pairs", "message": "must be Int", "found": "a string", "rule": "Int" }
  ]
}
```

After:

```json
{
  "error": "invalid_body",
  "detail": "`Order.sku`: Use the format SKU-123456 (this value is \"nope\", which `valid_sku` refuses)",
  "field": "Order.sku",
  "rule": "valid_sku",
  "message": "Use the format SKU-123456",
  "refused": [
    { "path": "sku", "message": "Use the format SKU-123456", "found": "\"nope\"", "rule": "valid_sku" },
    { "path": "pairs", "message": "must be Int", "found": "a string", "rule": "Int" }
  ]
}
```

## What changed

- `corvid-public-json`, `calc_rule_answers`: `AlsoRefused` holds each
  value a rule refused as a `RefusedByRule`, not as a finished list
  entry, so it can write the answer's own keys. `add_to` gives back the
  rule's refusal when it is now first in the list, and `add_to_answer`
  then calls `RefusedByRule::describe_as_first`, the one place that
  writes those keys. `rules_refused`, the answer for a rule's refusal
  alone, is built by the same function, so the two cannot drift.
- `corvid-vm` (`hold_passed_over`) and `corvid-runtime`
  (`ffi_bridge/decoded_rules.rs`, `refused_among`): each passes the
  `RefusedByRule` to `push` where it passed the entry. Nothing else in
  either changes. Every path of a built server answers through
  `add_to_answer`.
- `corvid-runtime`, a built server reading a form or a query: a value
  left to a calc rule was listed under the word `struct` where the
  record's name belongs, because the reading took the name from the
  type's display form, which has no names. Nothing read that name until
  now, when it would have answered `"field": "struct.sku"`. The test that
  compares the two servers caught it. `typed_json.rs` gains
  `plan_record_name`, and `text_record` in `route_runner_exports.rs`
  uses it. In its own commit.
- `corvid-cli`: a refused form or set of flags for an action
  (`TextRefused`) keeps the rule's refusal that was put first and writes
  the same keys in its body. A route's body, form and query and an
  action's JSON input already answer through `add_to_answer`.
- The backend guide says which keys are outside the list for each kind
  of first refusal. It also said a value of the wrong kind is always told
  first; that has not been true since the list was put in reading order,
  and the sentence is corrected.

## Decided

- **When a calc rule refused the first value, the answer's own keys are
  exactly what that rule's refusal alone answers:** `detail`, `field`,
  `rule`, and `message` when the author wrote one. `error` is unchanged.
  The decoder's keys (`path`, `expected`, `found`, and an action's
  `parameter`) are taken out. The proposal gives the two sets of keys as
  two kinds of answer, and the promise is that they describe the first
  entry; leaving `path: "pairs"` beside `field: "Order.sku"` would break
  it. A caller that fixes the later value and sends again gets the same
  keys with a shorter list, which is the reason for choosing this shape
  over a new one.
- **A form's `detail` for a rule's refusal is the rule's own sentence,**
  as a form whose only refusal is the rule's has always been answered
  (`` `Order.sku`: Use the format ... ``), not the labelled sentence a
  form gives a value its type refused (`Seats: ...`). The other choice
  would give one value two different sentences depending on whether
  another field was also wrong. The labelled form for a rule's refusal,
  alone and beside others alike, is a change to an existing answer and is
  left for its own decision.
- **When the decoder's refusal is first, nothing changes,** and a unit
  test compares the bytes.
- **A decoder's refusal that names no value keeps its keys.** If the
  decoder's answer has no `refused` list of its own, its `detail` says
  something no entry says, so it stays even when rules add entries. No
  request is known to reach this.
- An existing test (`a_form_and_a_query_name_every_refused_field`)
  asserted the wrong answer: `detail` beginning `form param` while the
  first entry was `sku`. It now asserts the detail is about `sku`.

## Found and not changed

- An action that takes one record as its whole input answers JSON that
  does not decode as `invalid_body`, and JSON a calc rule alone refuses as
  `invalid_input`. Both servers do. This change keeps whichever `error`
  the answer had, so `{"sku":"nope","pairs":"two"}` is `invalid_body` and
  the same request with `pairs` corrected is `invalid_input`. An `error`
  keeps its meaning under the stability promise, so making them one is a
  decision of its own and is not taken here.
- A form's `detail` for a calc rule's refusal names the field by its
  type (`` `Order.sku` ``), where a value its type refused is named by the
  field's label (`Seats: ...`). See "Decided".

## Tested

All on Linux (WSL), one run each.

- Without the fix, with the new tests: `serve_calc_rules` failed on the
  new test (a route's JSON body answered `detail` about `pairs` and no
  `field`) and on the corrected form test; `native_route_calc_rules`
  failed on the built server the same way. With the fix all pass.
- `corvid-public-json`, the library's tests: 41 passed. Two are new: a
  rule's refusal first gives exactly the answer the rule's refusal alone
  gives, with no `path`, `expected`, `found` or `parameter`; a decoder's
  refusal first leaves the answer's bytes as they were, several rules'
  refusals first describe the first of them, and an answer with no list
  of its own keeps its `detail`.
- `corvid-cli`, `serve_calc_rules`: 9 passed against a real server. The
  new test sends a rule-refused value before a value of the wrong kind as
  a route's JSON body, form and query, an action's JSON input and form,
  and a record beside another parameter, and checks every key outside the
  list; then a decoder's refusal first, for an action's parameter and a
  form.
- `corvid-cli`, `native_route_calc_rules`: passed. It builds a server
  and compares it with `corvid serve` on 31 requests, two of them new,
  and now also checks the keys outside the list on the built server for
  the six ways above.
- `corvid-cli`: `serve_actions`, `serve_failure_pages`,
  `serve_public_json`, `serve_smoke`, `serve_activity`, `act_command`,
  `act_remote` and `native_routes` passed. They read refusals.
- `corvid-vm`, the calc rule tests: 10 passed. `corvid-runtime`, the
  library's tests whose names match `refused`, `browser_answers` or
  `decoded_rules`: 72 passed.
- `cargo check --workspace --all-targets`: clean.

## Not tested

- The rest of the workspace's tests: CI runs them.
- `corvid act` with flags where a calc rule refuses the first flag
  beside a later one of the wrong kind: it prints one line per entry of
  the list and does not read the keys outside it; no test of its own.
- The failure page a browser gets for a route's refused form in this
  case. It shows the answer's `message`, which is now the first value's;
  no test drives it for a mixed refusal.
- A request with more than fifty refused values, where the list is cut.
- Windows and macOS.

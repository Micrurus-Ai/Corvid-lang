# Calc rules on a built server's requests

Step (b1) of native calc rules ([proposal](../docs/proposals/calc-refinements.md), "Native code, in detail").

## What changed

- A built program registers a table of its calc rules' compiled entries when it starts; the runtime runs one on a value's bits under the rule's budget (`rule_entries`).
- The route runner decodes a route's query, form and body, and an action's input, with calc rules left to it, walks the decoded value by its type with the walk every engine shares (`corvid_public_json::for_each_calc_field`), and runs each rule (`ffi_bridge/decoded_rules.rs`).
- The refusal body moved to `corvid_public_json::calc_rule_answers`; `corvid serve` and the route runner both build it there. Serve's answers are unchanged.
- A rule that runs out of rounds during that check answers the request instead of ending the runner with a bare exit: `500 rule_not_checked` on a route, the action's `400` on an action, as serve answers each.
- An action's rules run once every input is decoded, so a value not of its type is answered first, as serve does.
- The native refusal lifts for route handlers and actions. Job arguments are refused by both engines' decoders alike, so they need no narrowing; `json.decode`, tool and model answers and table rows stay refused by name (b2).

## Decisions

- The check runs in the runtime after decoding, not inside the decoder, so the decoder stays one function for every engine and the walk is the shared one.
- Matching serve exactly took precedence over correcting it: serve answers a rule that cannot run on an action's input as `400`. That is filed on the backend roadmap, not changed here, since no answer under `corvid serve` may change in this work.

## Found and fixed

- The interpreter could report one refusal past `MOST_REFUSED` when a record's two fields were both refused at the limit, and run one rule more. Fixed with a test that fails before.

## Filed

- A rule that cannot run on an action's input is answered as the caller's mistake (both servers).
- A path parameter's record cannot hold a calc rule (both servers refuse every value).

## Tested

- `corvid-cli` `native_route_calc_rules`: 22 requests on both servers (accepted, refused with and without a message, several at once, inside a list, a variant's payload, a form, a query, a rule that does not finish, actions by JSON and form), same status and body.
- `serve_calc_rules` 7/7, `native_routes` 23/23, `calc_refinements` 7/7, `calc_rules_native` 5/5; lib tests of corvid-public-json, corvid-vm, corvid-runtime, corvid-driver; `cargo check --workspace --all-targets`; corpus verify.

## Not tested

- Two requests' rules running at once in one runner (a runner serves one request).
- A `Secret` field refused in a request (the reader that shows it is the one step (a)'s Secret test holds).
- A rule not in the compiled program, on a built server: no program can produce one today.

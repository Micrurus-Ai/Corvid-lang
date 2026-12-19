# A built server names every refused value

Desktop found this while fixing it for `corvid serve` (#1013). A request with a value not of its type and a value a calc rule refuses was answered by a built server with only the first. For example, `POST /order {"sku":"sku 1","pairs":"two"}` named `pairs` but not `sku`. The route runner ran calc rules only on a value that decoded, and answered a failed decode before any rule ran.

Now the runner reads with `corvid_public_json::leaving_calc_rules_and_listing_them`. When the decode fails, it reads each listed value again as its field's type, through the plan it was read with (`typed_json::passed_over_value`). It runs the field's compiled rule and adds what the rule refuses with `AlsoRefused`, the merge `corvid serve` calls. The new step is `decoded_rules::answer_refused_with_rules`, and it covers:

- a route's JSON body, query and form;
- an action's whole input, each of its parameters (placed after the refusals of the parameters before it, under the parameter's name), and its form.

The text reader (`text_record`) now hands its refusal back instead of answering from inside, so the rules can run first. It calls `refinement_violation_in` with the record's name, so a refusal names the type that declares the field.

A value shown in a refusal is encoded as any refusal shows it, with a `Secret` redacted.

Tested:
- `native_route_calc_rules`: 29 requests, the same status and body from both servers. Eight of them mix a value not of its type with a value a rule refuses:
  - a JSON body, in both orders;
  - a list;
  - a form;
  - a query;
  - an action's whole input;
  - an action's form;
  - an action's parameters.

  The built server's answer names `[sku, pairs]` and `[sku, order.sku]`.
- `corvid-runtime` library tests (826).
- `cargo check --workspace --all-targets`.

Not tested:
- A value that does not read again as its type. It cannot happen, because the decoder has just read it; if it did, the answer would be the rule-not-checked failure.
- Windows.

# A built server's rule refusals use the shared writer

`route_runner_exports::text_record`, which reads a built server's query, form and body text into a record, built the refusal for a field's `where` rule by hand: the problem from `decoded_text_refused`, what was found (the one text sent, or what the rule measured for a list), and the rule's name. `corvid-public-json` now has the one writer for that refusal, `Refused::text_by_rule`, which `corvid serve` uses, so the copy is replaced by a call to it.

## Tested

No answer changes: the function does what the copy did. Run against what the change touches:
- `native_routes::the_built_server_answers_every_request_as_corvid_serve_does`, which holds a list refused as "a list of 3 items" by both servers;
- `declared_field_labels` and `native_route_calc_rules`, which post forms to a built server.

All passed.

# A served action that takes its caller replays

**What was weak.** `corvid replay <trace> --source main.cor` of a request `corvid serve` recorded failed for any handler that takes a route's own record:

- an action with `by: Caller`: "failed to convert recorded arg for `by: RouteParams(...)`: expected `route path params`, got `object`";
- every route, since a route's handler always takes `path`, even with no path parameters.

The trace records such a record as a plain object of its fields, which is right. Replay read each recorded argument with `json_to_value`, which has no case for a route's records: they have no entry in the type table. The server already read the same objects back for held requests, with a decoder of its own in `serve_cmd/held_requests.rs` that replay could not call.

Probing further found a second gap of the same kind: a trace records an argument in its public form where the type has one (a choice as its name, an `Option` as its value or `null`), and `json_to_value` reads neither. An action given a choice or an `Option` did not replay either ("expected `Option<String>`, got `string`").

**The change.**
- `corvid_vm::json_to_argument(name, json, type, types)` reads one recorded argument back: a route's record (and an `Option` of one, the caller of a route that lets anyone in) field by field; anything else with `json_to_value`, then the public mapping's decoder. The caller is named `actor`, as `caller_value` builds it; any other record after its parameter, as the server names `path`.
- Replay (`corvid_driver::replay`, also used by `corvid eval` promotion and test-from-traces) and the server's held requests both call it. The held-request decoder is removed: one reader for both.
- The message for a recorded argument that does not read says what it is in Corvid's words (`by: Caller`), not the compiler's debug form (`RouteParams([...])`).

**Alternatives.** Adding the route-record case to `json_to_value` itself: it has no parameter name to give the record, and it is the decoder for tool results and model replies, where a route's record never arrives. Decoding with the public mapping first: a held request is stored in `value_to_json`'s form, whose `Option` envelope the public decoder does not read, so the order that keeps every held request reading as it did is `json_to_value` first.

**Tested.**
- `a_served_run_replays.rs`: serve a program, call an action that takes `by: Caller` (signed in), an action given a choice and an `Option` (with the note and without), and a route that reads `path`; replay each trace; the same answer. All three tests seen failing before the change, with the messages above, and passing after.
- `serve_held_requests.rs`, `replay_finds_its_program.rs`, `c3_replay_integration.rs`, the `corvid-driver` replay tests, `corvid-vm`'s unit tests, `cargo check --workspace`.

**Not tested here.**
- A built server's traces. Native code records a route's records as plain objects too (`route_parameter_record.rs` makes them records), and replay reads the trace through this same decoder, so they should now replay; no built server was run. Its traces also name no program, so `--source` is needed.
- Windows: run in WSL only.

# A built server's actions carry untyped JSON

Readiness 768, its second part. #1606 let a built server's route and a built job runner carry a `JsonValue`. A built server still refused an action that takes or answers one ("its answer, `JsonValue`, has no native JSON form"). `corvid serve` runs such an action, and its assistant and generated clients reach it through the same declaration.

**What changed.** The route runner's check for an action now asks `native_edge_answer_type`, the rule a route already asks. So an action's inputs and answer may hold a `JsonValue`, alone or in a record, sent and read as the JSON itself. Nothing else changed:
- The shared codec reads and writes the JSON.
- The trace records it, as #1606 made it.
- The application contract and the published description come from the one generator both servers use.

**What both servers do alike.** The new test sends the same requests to `corvid serve` and to a built server, and the answers match on each:
- a nested order, with an escaped quote, `2.0` and `null`, passed through unchanged;
- a bare `7`;
- a record holding a `JsonValue`;
- a missing input, refused with the same field-level refusal;
- a body that is not JSON (`invalid_json`);
- a form, which cannot carry untyped JSON, refused with the same `415`.

Both servers also publish the same description of each action.

**Still refused, by name.** A table column of one: storage, migrations and queries. It stays on 768.

**Three tiers.** One action definition now serves a person's request, an assistant's tool call and a built server alike with untyped JSON, and the form is refused in words that say to send JSON.

**Tested (macOS).**
- New: `an_action_carries_untyped_json_alike_on_both_servers`. It fails without the change: the built server does not build ("action `file_order`: its answer, `JsonValue`, has no native JSON form").
- Also passed:
  - corvid-codegen-cl lib 88 and the tour catalog 6.
  - From corvid-cli: `a_route_carries_untyped_json_alike_on_both_servers` 1, `a_json_route_that_returns_an_error_answers_its_status` 1, `native_routes` 29, `a_built_server_serves_the_application_contract` 1, `built_server_undo` 1 and `jobs_actions` 1.
- `cargo check --workspace --all-targets` is clean, and the launch check passes every gate.

**Not tested.** Linux and Windows locally; CI runs them. An action behind `@approval` that takes a `JsonValue` has no test of its own; its recorded arguments go through the trace rule #1606 widened.

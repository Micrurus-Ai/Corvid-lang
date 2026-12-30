# A connector carries untyped JSON in a built program

Readiness 766. The earlier JSON slices let a built program send and read a `JsonValue` in std:json, a prompt and a tool of its own. A connector operation that sent or read one was still refused by name. The design is a section of `docs/proposals/a-built-program-builds-json.md`.

## What changed

- **One rule for a call the program declares.** `native_host_tool_call_types` became `native_declared_call_types`: the rule for a tool of the program's own and, now, for a connector operation. It accepts a `JsonValue`, sent and read as the JSON itself, which is how the interpreter's connector sends and reads one (`json_to_value`). The runtime's own tools and a Python call keep `native_runtime_call_types`, so a Python function with a `JsonValue` is not widened by this change.
- **Codegen.** `lower_runtime_call` picks the rule by whether the call is one of the runtime's own tools (`is_native_runtime_tool`).
- **Driver.** `connector_native_problem` uses the new rule.

## What I found, and what I filed

- **Readiness 768.** A route's answer, a job's input and a table row holding a `JsonValue` are still refused by native code. Those places ask `native_public_json_type` and `native_json_encodable_type`, which this change does not widen; each needs its own proof under `corvid serve` and as a built server. Filed as 768.

## Tested

- New `crates/corvid-cli/tests/a_connector_carries_untyped_json_alike_on_both_engines.rs`: 1 passed. A loopback provider answers each request with the body it received.
  - The program POSTs a `JsonValue` body through two operations: one answers a `JsonValue`, the other a record holding one.
  - The test runs the program with `corvid run --target interpreter` and with `--target native`, and compares the printed answer and every request the provider received: method, URL and body.
  - Before the change, `corvid build` refused the program ("sends or reads a type with no native JSON form").
- The run in the next section passed.

## Re-run after the change

On macOS, every suite the change touches passed:

- `corvid-codegen-cl` lib 88 and parity 499.
- `corvid-driver` lib 378, `native_user_tools` 2 and `native_runtime_tools` 4.
- From `corvid-cli`: `native_connectors_run` 3, the new connector test 1, the connector in a module 1, the prompt with untyped JSON 1, the JSON builder 4, the generated MCP module 2, prompt images 1 and the fallback 2.
- The tour catalog 6.

`cargo check --workspace --all-targets` is clean, and the launch check passes every gate.

## Not tested

- Linux and Windows locally; CI runs them.
- A connector in `mock` or `replay` mode with a `JsonValue`. A `mock` mode runs on the interpreter only (`ConnectorMockMode`). Replay was not run with a `JsonValue` here.

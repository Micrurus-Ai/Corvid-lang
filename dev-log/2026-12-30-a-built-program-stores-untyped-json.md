# A built program stores untyped JSON in a table

Readiness 768, its last part. #1606 let a built server's routes and jobs carry a `JsonValue`, and #1612 its actions. A built program still refused a table column of one: `Event.add(label, value)` failed to build ("encoding `JsonValue` as JSON - a type in it has no native form"). `corvid run` and `corvid serve` store one, and a migration already writes the column as `JSON TEXT`.

**What changed.**
- A table call's argument and answer now ask `native_table_row_form` with untyped JSON allowed. The shared codec writes a `JsonValue` as the JSON itself, and the runtime's table code stores that text, as it does for the interpreter. Nothing in the runtime changed.
- `value.to_json()` on a `JsonValue`, alone or inside a record, list or option, now builds. It asks a new rule, `native_to_json_type`, which both the driver's check and code generation call, so the two cannot disagree. It was refused by name ("program calls `to_json` on `JsonValue`"); the interpreter writes it as the JSON it holds. Found while writing the test: a program reading a stored payload back as text needs it.
- `native_json_encodable_type` itself is unchanged. Forms, grounded prompts, a field's rule and the extern "c" wrapper still ask it, and none of them takes untyped JSON on the interpreter either.
- A `JsonBuilder` stays refused in both places, as on the interpreter.

**What both engines do alike.** The new test runs one program with `corvid run` and as a built binary, on one database:
- `1.0` keeps its decimal point, `-0.5e3` is `-500.0`, `é`, an emoji, a line break, `9007199254740993`, nesting and a bare string are stored and read back unchanged;
- the database holds the same text whichever engine wrote the row;
- each engine reads the rows the other wrote.

A second test sends the same requests to `corvid serve` and a built server: a posted body is stored and answered back, a missing row is `null`, and a body that is not JSON is refused alike. Both databases hold the same rows.

**Three tiers.** A webhook's payload, a model's answer or an assistant's tool input can now be kept as it came in a built server's table, and read back by a page, a job or an agent, with one column declaration and no hand-written serialization on either side.

**Tested (macOS).**
- New: `a_table_stores_untyped_json_alike_on_both_engines` (2 tests). Both fail without the change: the program build refuses `to_json` on a `JsonValue`, and the server build refuses the table call.
- Also passed:
  - corvid-codegen-cl lib 88 and parity 499; corvid-driver lib 378 and `native_builtin_inventory` 1.
  - From corvid-cli: `built_server_tables` 7, `a_key_the_table_numbers` 7, `untyped_json_reads_alike_on_both_engines` 1, `untyped_json_builds_alike_on_both_engines` 4, `a_route_carries_untyped_json_alike_on_both_servers` 1 and `native_routes` 29.
- `cargo check --workspace --all-targets` is clean.

**Not tested.** Linux and Windows locally; CI runs them. A Postgres database: its column type comes from the same migration planner, but no test stores a `JsonValue` there on a built program. A `where` query comparing a `JsonValue` column has no test.

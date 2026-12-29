# A built program reads its database's rows and untyped JSON

Readiness 382, slice 2 of "a built program opens its own database". A built program could write its own database and count rows, but not read a value back. `db_query_rows` answers `JsonValue`, and `JsonValue` had no native form, so `corvid build` refused it along with `std:json`'s reads.

## What changed

- **Runtime.**
  - `ffi_bridge/json_value_object.rs` (new): a `JsonValue` is a reference-counted object of `corvid_typeinfo_JsonValue` (in `alloc.c`). Its box holds the interpreter's own `Arc<serde_json::Value>`.
  - `==` compares the JSON, as the interpreter does, through `corvid_json_value_eq` and an `EqualityLayout::JsonValue` for the structural walker.
  - `typed_json.rs`: the shared codec's `json` builder and reader make and read that object. A `JsonValue`'s public form is the JSON itself, as `corvid-public-json` and `corvid-vm/src/conv.rs` already had it, so no second path carries one.
  - `json::dispatch_read` answers `json_parse` and the six `json_get_*` reads from the functions the interpreter's tools call. `corvid_runtime_call` calls it before `call_tool`, so nothing is recorded, as the interpreter records nothing for these pure reads.
  - `corvid_db_call` runs `db_query_rows_tool`.
  - The gates `is_native_runtime_tool` and `is_native_db_tool` name the new tools.
- **Codegen.** A `JsonValue` lowers as a refcounted native value: its typeinfo, `==` and `!=`, the equality layout and the ownership lists, as `DbHandle` does. `native_runtime_call_types` accepts a `JsonValue` only for the standard tools that make and read one. A runtime call's arguments, already judged with the call, are encoded by plan (`lower_encode_by_plan`).
- **Still refused, by name** (readiness 764):
  - the JSON builder;
  - a run whose result is a `JsonValue`;
  - a prompt, or a tool of the program's own, that sends or reads one. My first version let those through as a side effect, with no test on both engines; the driver's prompt test caught it, and I narrowed the change.

The design is in `docs/proposals/a-built-program-reads-untyped-json.md`.

## Tested

- New `crates/corvid-cli/tests/untyped_json_reads_alike_on_both_engines.rs`. The same program runs on both engines, and the printed output is byte for byte the same. It covers:
  - rows written and read back, and a refused query;
  - every accessor, with its `Err` for a missing field and for a field of another type;
  - nested objects and arrays, and bad JSON;
  - `==` with keys in another order;
  - values kept in a list and in a record.

  It also holds that both engines record the same trace events, with no `std:json` call. Before this change, `corvid build` refused the program.
- Passed:
  - `corvid-runtime` lib (1282), `corvid-abi` (all), `corvid-codegen-cl` lib (88) and parity (499);
  - `corvid-driver` lib (378), with the refusal tests now naming the builder, and `native_runtime_tools` (4, with the json reads listed);
  - `executing_json_through_driver` (7), `a_built_program_opens_its_own_database` (3) and `executing_sqlite_through_driver` (3);
  - `corvid-cli`'s `a_generated_mcp_module_runs_alike_on_both_tiers`, `stdlib_configuration` and `a_result_holding_a_database_handle_prints_alike`;
  - `corvid-tour-catalog`.
- Clean: `cargo check --workspace --all-targets` and `launch_check.py --on-a-pull-request`.

## Not tested

- Windows and Linux locally; CI runs them.
- A built server's route that reads rows. It reaches the same runtime calls, but no test runs one.

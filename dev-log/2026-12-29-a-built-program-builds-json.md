# A built program builds JSON, and prints a JSON value

Readiness 764, slice 1. It widens 382, which let a built program read untyped JSON. `corvid build` still refused three things:
- `std:json`'s builder: `json_object_new`, the `json_object_set_*` calls and `json_object_finish`;
- a run whose result was a `JsonValue` or a `JsonBuilder`, alone or inside another value;
- by name, a prompt or a tool of the program's own that sends or reads a `JsonValue`.

This slice builds all three, closing 764. The design is in `docs/proposals/a-built-program-builds-json.md`.

## What changed

- **Runtime.**
  - `ffi_bridge/json_builder_object.rs` (new): a builder is a reference-counted object of `corvid_typeinfo_JsonBuilder` (in `alloc.c`). Its box holds the interpreter's own `Arc<Mutex<Map>>`. `==` is `Arc::ptr_eq`, as on the interpreter, through `corvid_json_builder_eq` and an `EqualityLayout::JsonBuilder`.
  - `ffi_bridge/json_builder_exports.rs` (new): `corvid_json_builder_call` has `corvid_db_call`'s contract. The builder is passed apart from the JSON arguments, because a builder has no JSON form. It answers from `json::dispatch_build`, which calls the functions the interpreter's tools call. `json_object_set_*` answers with the same object, retained, so a change through one name is seen through every other. Nothing is recorded, as on the interpreter.
  - `json::shown_value`, `json::shown_builder` and `json::builder_fields` write a printed `JsonValue({..})`, a printed `JsonBuilder(N fields)`, and a builder's fields inside a printed or recorded result. `corvid_json_value_display` and `corvid_json_builder_display` hand the first two to native code.
  - The builder tools join `is_native_runtime_tool`.
- **Shared codec.** `corvid-public-json`'s `ValueReader` gains `json_builder`. It refuses by default, so `.to_json()`, a route's answer and a tool argument still refuse a builder on both engines. Only native code's reader writes one, for a run's printed and recorded result. Decode plans can name `JsonBuilder`; no JSON decodes into one.
- **Codegen.**
  - A `JsonBuilder` lowers as a refcounted native value: its typeinfo, `==`, its equality layout and the ownership lists.
  - A builder call goes to `corvid_json_builder_call`, with the builder passed as the handle. A builder answer needs no plan.
  - `native_printed_result_type` accepts a `JsonValue`, and a `JsonBuilder` wherever a database handle is accepted.
  - The entry agent prints a bare `JsonValue` or `JsonBuilder` through the runtime's display functions.
- **Driver.**
  - Every `std:json` tool now runs natively, so the two `std:json` refusal sentences could no longer be reached. I removed them, and std:json left the list of refused modules.
  - A module an earlier `corvid add mcp` wrote builds its arguments with the builder. It used to be refused with advice to regenerate it; now it builds and runs alike on both engines. Its test asserts that instead of the refusal.

- **Prompts.** A prompt's answer and arguments may hold a `JsonValue`, written as the JSON itself. That rule is `native_prompt_reply_type` and `native_prompt_argument_type`, which codegen and the driver both ask. Nothing else that crosses as public JSON is widened: a route's answer, a job's input and a table row each need their own proof on both engines. The driver test that held a `JsonValue` prompt refused now holds that it builds. It also holds that a `JsonBuilder` argument, which has no JSON form, is refused by name.
- **A tool of the program's own.** It is judged by `native_host_tool_call_types`, which accepts a `JsonValue`. Codegen picks the rule by whether the runtime performs the call (`runtime_call_ops`). The driver uses it for a host tool. `corvid-test-tools` gains `file_order`, which takes and answers `serde_json::Value`.
- **Still refused, by name:** a connector operation with a `JsonValue`. It was never part of 764; filed as 766.

## What I found, and what I did

- **The interpreter and the public JSON mapping disagree about a builder's JSON form.**
  - The public JSON mapping says a builder has no JSON form (`.to_json()` refuses it).
  - The interpreter prints a builder inside a record as its fields, and records it that way in a trace.
  - Both are kept. The fields are written only in a run's printed and recorded result, the places where a database handle is also written. That way a built program prints and records what the interpreter does, and no new place accepts a builder.
- **`corvid-vm` writes the three printed forms with its own code** (`value/display.rs`, `repl_display.rs`, `conv.rs`). It is the other session's area, so I did not touch it.
  - The new test holds the two copies alike.
  - I messaged Desktop offering the one-line swap in each place. Delivery was not confirmed.

## Tested

- New `crates/corvid-cli/tests/untyped_json_builds_alike_on_both_engines.rs`: 4 passed. It runs four programs on both engines and compares the printed lines, the sorted trace events and the recorded `run_completed` result:
  - a builder changed through a second name, a key set twice, quoted text, a whole `Float`, `finish` as a snapshot, `==`, and builders in a list;
  - a bare `JsonValue`;
  - a bare `JsonBuilder`;
  - both inside a record in a `Result`.

  The test also checks that neither engine records a `std:json` call. Before the change, `corvid run --target native` refused each program.
- New `crates/corvid-cli/tests/a_prompt_sends_and_reads_untyped_json_alike_on_both_engines.rs`: 1 passed. Two prompts run on both engines from recorded answers:
  - one takes and answers a `JsonValue`;
  - one answers a record that holds one.

  A recorded answer is found only when the question matches it, so the passing answer also shows that both engines asked the same text. The test compares every trace event, including both `llm_call`s with their rendered text and arguments. Before the change, `corvid build` refused the program.
- New `a_user_tool_sends_and_reads_untyped_json_the_same_on_both_tiers` in `crates/corvid-driver/tests/native_user_tools.rs`: the file's 2 tests passed. The interpreter, with the same implementation, and a binary built with the test tools library both run a program whose own tool takes and answers a `JsonValue`. The test compares the answer and the recorded arguments. Before the change, `native_ability_with_tools` refused the program.
- `a_generated_mcp_module_runs_alike_on_both_tiers`: 2 passed. An earlier module that uses the builder, rebinding it with `args = json_object_set_string(args, ...)`, now builds and answers what the interpreter answers.
- These also passed:
  - `corvid-runtime` lib (1282);
  - `corvid-abi` (all);
  - `corvid-public-json` (116);
  - `corvid-codegen-cl` lib (88) and parity (499);
  - `corvid-driver` lib (378), `native_runtime_tools` (4), `executing_json_through_driver` (7), `a_built_program_opens_its_own_database` (3) and `executing_sqlite_through_driver` (3);
  - `corvid-cli`'s `untyped_json_reads_alike_on_both_engines`, `stdlib_configuration` and `a_result_holding_a_database_handle_prints_alike`;
  - `corvid-tour-catalog`.
- By hand: checked arithmetic stops an overflowing `Float` before it reaches a builder, alike on both engines.

## Not tested

- Linux and Windows locally; CI runs them.
- A poisoned builder lock. Nothing in a built program can poison it. If it happens, both engines stop with a runtime error.
- A builder in a built server's route. A route's answer refuses a builder on both engines, and nothing else in a route differs.

# A built program builds JSON, and prints a JSON value

Status: built 2026-12-29. Readiness 764, which widens [a built program reads untyped JSON](a-built-program-reads-untyped-json.md).

## What is wrong

A built program reads untyped JSON, but it cannot build any, and it cannot print the JSON it read. `corvid build` refuses `json_object_new`, the four `json_object_set_*` calls and `json_object_finish` by name. It also refuses a run whose result is a `JsonValue` or a `JsonBuilder`, or holds one. This program runs under `corvid run` and is refused by `corvid build`:

```corvid
import "std:json" use json_object_new, json_object_set_int, json_object_set_string, json_object_finish

agent receipt(order: Int, customer: String) -> String:
    body = json_object_new()
    json_object_set_int(body, "order", order)
    json_object_set_string(body, "customer", customer)
    return json_object_finish(body)
```

## The design

A `JsonBuilder` in native code is built the way a `JsonValue` and a `DbHandle` already are:

- **The object.** A builder is a reference-counted heap object of its own type, `corvid_typeinfo_JsonBuilder`. Its payload points to a boxed `Arc<Mutex<Map>>`, the builder the interpreter holds in `Value::JsonBuilder`. One runtime module, `ffi_bridge/json_builder_object.rs`, is the only code that opens the box.
- **The calls.** A builder has no JSON form, so it never crosses as JSON. Native code passes it apart as the object itself, the way a `std:db` call passes its handle: through `corvid_json_builder_call`, which has `corvid_db_call`'s contract. That export answers from one runtime function, `json::dispatch_build`, which calls the same `crate::json` functions the interpreter's tools call.
- **Changes in place.** `json_object_set_*` changes the map in place and answers the builder it was given. Native code answers with the same object, retained, so every name that holds the builder sees the change, as on the interpreter.
- **Not recorded.** Neither engine records these calls.
- **Equality.** Two builders are equal when they are one builder, as on the interpreter (`Arc::ptr_eq`).
- **Printing.**
  - A run whose result is a `JsonValue` or a `JsonBuilder` on its own prints the interpreter's words: `JsonValue({"a":1})` and `JsonBuilder(2 fields)`. Native code gets that text from `json::shown_value` and `json::shown_builder`.
  - Inside a record, a list or a result, a `JsonValue` prints as its JSON. A builder prints as the fields it holds now (`json::builder_fields`), which is also what a trace records for a run's result. This applies only where a database handle may be written: in a run's printed and recorded result (`native_printed_result_type`).
  - Everywhere else, a builder still has no JSON form, on both engines: `.to_json()`, a route's answer and a tool's argument. `corvid-public-json`'s `ValueReader::json_builder` refuses by default, and only native code's reader writes one.

The interpreter's own `Display` and `value_to_json` in `corvid-vm` still write these forms themselves. A test runs one program on both engines and compares the printed text and the recorded result, so the two stay alike. Moving `corvid-vm` onto the shared functions is a one-line change in each place, in the other session's area. It is offered to that session.

## Prompts

A prompt's answer and arguments cross in the public JSON form, through the embedded plan. A `JsonValue`'s form is the JSON itself, which the codec already reads and writes. So a prompt that takes or answers a `JsonValue`, alone or inside a record, is accepted by two rules of its own, `native_prompt_reply_type` and `native_prompt_argument_type`. Both codegen and the driver's tier check use them. No other place a value crosses (a route's answer, a job's input, a table row) is widened by this change. Each of those needs its own proof on both engines.

## A tool of the program's own

A tool of the program's own (`--with-tools-lib`, `host_tools::is_host_tool`) is judged by `native_host_tool_call_types`. That is `native_runtime_call_types` with a `JsonValue` accepted, sent and read as the JSON itself, which is what the interpreter's tool call sends and reads. The tools library's `#[tool]` wrapper already takes and answers `serde_json::Value` through serde.

## A connector operation (readiness 766)

A connector operation is also a call the program declares. It is judged by the same rule as a tool of the program's own, now named `native_declared_call_types`: a `JsonValue` in its arguments or answer is the JSON itself, the form the interpreter's connector sends and reads (`json_to_value`). Codegen picks the rule by whether the call is one of the runtime's own tools (`is_native_runtime_tool`).

## Still refused, by name

- **Nothing that std:json, a prompt, a tool or a connector sends or reads.**
- **A route and a job carry one too (readiness 768).** A built server's route answers, streams or takes as its body a `JsonValue`, alone or in a record, and a built job runner takes and answers one, each as the JSON itself, as `corvid serve` and the interpreter's job executor do. The rule is one pair in `public_json.rs`, `native_edge_answer_type` (what is sent) and `native_edge_input_type` (what is read), which the route runner and the job runner both ask. A trace records one as the JSON it holds (`native_recorded_value_type`), as the interpreter records it.
- **An action carries one too.** A built server's action takes and answers a `JsonValue`, alone or in a record, by the same rule as a route (`native_edge_answer_type`). A form cannot carry one, and both servers refuse such a form with the same `415`. The application contract and the published description come from the one shared generator, so both servers describe the action alike.
- **A table column** of one is stored and read as the JSON itself, the same text whichever engine wrote it, and `.to_json()` on one builds (done 2026-12-30). Nothing is still refused.

## Alternatives considered

- **Pass the builder as the JSON it holds.** `json_object_set_*` would then answer a new map, and a change made through one name would not reach another. On the interpreter it does. Rejected.
- **Route the builder calls through `corvid_runtime_call` with a handle argument.** That function's arguments are JSON texts, and a builder has no JSON form. Its own export, shaped like `corvid_db_call`, keeps "no JSON carries a builder" true. Chosen.
- **Print a builder in a record as `JsonBuilder(N fields)`.** The interpreter writes its fields there, and a trace records them, so a built program must write them too. Rejected.

## The three tiers

- **Backend.** A built program or a built server writes JSON whose shape it does not declare, such as a webhook's payload or a third party's request body. It does this with the builder an interpreted program uses.
- **Interface.** Nothing new. A route's answer still cannot be a builder, on either engine.
- **AI.** Nothing new. A builder reaches a model only as the text `json_object_finish` gives.

## The test

`crates/corvid-cli/tests/untyped_json_builds_alike_on_both_engines.rs` runs four programs on the interpreter and as a built binary. For each one, it compares the printed lines, the trace events and the recorded result. The programs cover:

- a builder changed through a second name;
- `finish` taken as a snapshot;
- `==`;
- builders kept in a list;
- a bare `JsonValue`;
- a bare `JsonBuilder`;
- both held in a record inside a `Result`.

It also checks that neither engine records a `std:json` call.

## Stability

No program that ran changes what it prints. A program that `corvid build` refused now builds. No answer under `corvid serve` changes: the server runs on the interpreter, whose code is unchanged.

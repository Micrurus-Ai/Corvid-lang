# A built program reads untyped JSON and its database's rows

Status: built 2026-12-29. Readiness 382, slice 2 of [a built program opens its own database](a-built-program-opens-its-own-database.md).

## What is wrong

A built program can open its own database, write to it and count rows, but it cannot read a value back. `db_query` answers one `DbResult` per row, which holds counts, not columns. `db_query_rows` answers each row as a `JsonValue`, and `corvid build` refuses it, because `JsonValue` has no native form. For the same reason, `std:json`'s untyped reading (`json_parse` and the `json_get_*` accessors) is refused. This program runs under `corvid run` and is refused by `corvid build`:

```corvid
import "std:db" as db
import "std:json" as json

agent oldest_open_order(customer: String) -> Result<String, String>:
    handle = db.db_open("orders.sqlite")?
    rows = db.db_query_rows(handle, "select id, placed from orders where customer = ?1 order by placed limit 1", [db.db_param_text(customer)])?
    for row in rows:
        return json.json_get_string(row, "id")
    return Err("no open order")
```

## The design

A `JsonValue` in native code is built as a `DbHandle` already is (`ffi_bridge/db_handle_object.rs`):

- **The object.** It is a reference-counted heap object of its own type, `corvid_typeinfo_JsonValue`. Its 8-byte payload points to a boxed `Arc<serde_json::Value>`, the very value the interpreter holds in `Value::JsonValue`. Compiled code retains, releases and passes the object and never reads it. One new runtime module, `ffi_bridge/json_value_object.rs`, is the only code that opens the box. The allocator drops the box when it frees the object.
- **Crossing to the runtime.** A `JsonValue`'s public JSON form is the JSON itself. That is already so in the shared codec (`corvid-public-json`, "`JsonValue`: the JSON itself") and in the interpreter (`corvid-vm/src/conv.rs`). Native code's builder and reader for that codec gain the one case: decoding a `JsonValue` position builds an object around the JSON found there, and encoding one writes the JSON it holds. So `db_query_rows`'s answer (`Result<List<JsonValue>, String>`) decodes through the typed decoder every runtime call already uses, and an argument of type `JsonValue` encodes as any argument does. No second path carries it.
- **The `std:json` reads.** `json_parse` and the six `json_get_*` tools are pure. The interpreter runs them in place (`dispatch_stdlib_json_tool`), with no trace event, no journal entry and no replay substitution. A built program must not route them through `Runtime::call_tool`, which records each call: the traces of the two engines would differ, and replay of a trace one engine wrote would diverge on the other. So `corvid_runtime_call` answers them from one runtime function, `json::dispatch_read(name, args)`, which calls the same `crate::json` functions the interpreter's tools call, and records nothing. The shared functions already decide every answer (`parse`, `get_int` and so on); the new function only maps a tool name and JSON arguments onto them.
- **Equality.** Two `JsonValue`s are equal when their JSON is equal, as on the interpreter (`**a == **b`). The structural-equality walker gets a `JsonValue` layout that compares the boxed values, and `==` on two `JsonValue`s calls it.
- **The gate.** `is_native_runtime_tool` names the seven read tools, and `is_native_db_tool` names `db_query_rows`. `native_ability` then stops refusing them with no change of its own. A `JsonValue` becomes a native type for parameters, locals, returns, `Result` payloads, list items and record fields.

## Still refused, by name

- **The JSON builder** (`json_object_new`, `json_object_set_*`, `json_object_finish`). A `JsonBuilder` is a second opaque type, and a mutable one: `json_object_set_*` changes the builder and returns the same one. It is refused by name as today, with the refusal's pointer to a record's `to_json()`. Its widening is filed at the front of its section.
- **A prompt, or a tool of the program's own, that sends or reads a `JsonValue`.** The codec accepts a `JsonValue` only in the standard tools that make and read one. A prompt's answer, or a compiled tools library's, would cross the same way, but no test runs either on both engines yet, so each stays refused by name (`PromptTypeNotNative`, `ToolTypeNotNative`) until one does. Filed with the builder.
- **A run's result that holds a `JsonValue`.** An entry agent that returns one is refused by name, as today. Printing one needs the interpreter's shown form, `JsonValue(<json>)`, written by one function both engines call, as #1573 did for a handle. Filed with the builder.

## Alternatives considered

- **Carry a `JsonValue` as its JSON text in a `String` slot.** Every accessor would parse the text again, and `==` would compare spellings, not values (`{"a":1,"b":2}` against `{"b":2,"a":1}`), where the interpreter compares values. Rejected.
- **Route the reads through `call_tool`.** The built program would record seven kinds of tool call the interpreter never records, so the traces differ, and replay serves a call one engine never made. Rejected.
- **Lower `json_get_*` into compiled code.** This would be a second copy of the rules `crate::json` already holds (a missing field, a field of another type, an integer out of range), which would drift. Rejected.

## The three tiers

- **Backend.** A built program or a built server reads the rows of its own database, and parses JSON whose shape it does not declare, such as a webhook's body or a third party's payload kept as text.
- **Interface.** Nothing new. A route that answers from such rows answers as it does on `corvid serve`.
- **AI.** Nothing new. A `JsonValue` reaches a model only as an argument the program passes, as today. `db_egress_read` and `json_egress_read` apply in a built program as on the interpreter.

## The test

One test runs the same program on the interpreter and as a built binary, and compares what each prints:

- rows written with `db_execute` and read back with `db_query_rows`, each column read with `json_get_int`, `json_get_string`, `json_get_float` and `json_get_bool`;
- `json_parse` of good and bad text, `json_get_object` and `json_get_array` on nested values, and each accessor's `Err` for a missing field and for a field of another type;
- `==` on two values parsed from text with keys in a different order (equal), and on two different values (not equal);
- a `JsonValue` passed to an agent and returned from one, kept in a list and in a record.

It also checks that a run under `--trace` records no `std:json` call on either engine.

## Stability

No program that builds today changes: every program that calls these tools is refused by `corvid build` today. Nothing in `corvid-vm` changes, so the interpreter's answers do not change, and no answer under `corvid serve` changes.

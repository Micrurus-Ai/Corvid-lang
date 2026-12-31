# A built program opens its own database

Status: slice 1 built, 2026-12-26 (readiness 378). Slice 2 built, 2026-12-29 (readiness 382), in [a built program reads untyped JSON](a-built-program-reads-untyped-json.md).

## What is wrong

`std:db`'s hand-opened SQLite works on the interpreter only. This program runs under `corvid run`, and `corvid build` refuses it at `db_open` ("program calls `db_open` from std:db, which runs on the interpreter only"):

```corvid
import "std:db" as db

agent count_open_orders(customer: String) -> Result<Int, String>:
    handle = db.db_open("orders.sqlite")?
    rows = db.db_query(handle, "select id from orders where customer = ?1 and open = 1", [db.db_param_text(customer)])?
    return Ok(rows.length())
```

A team that keeps a small database of its own, a cache, a queue or a local index, cannot ship the program as a binary. Declared tables build; a database opened by hand does not.

## The design

A `DbHandle` in native code is built the way a `Secret` already is (`ffi_bridge/secret_object.rs`):

- **The handle.** It is a reference-counted heap object of its own type, `corvid_typeinfo_DbHandle`. Its 8-byte payload points to a boxed `Arc<DbHandleInner>`, the very value the interpreter holds in `Value::DbHandle`. Compiled code retains, releases and passes the object and never reads it. One new runtime module, `ffi_bridge/db_handle_object.rs`, is the only code that opens the box. The allocator drops the box when it frees the object, which drops the `Arc`, which closes the connection when the last handle goes.
- **The calls.** Two runtime entry points:
  - `corvid_db_open(path) -> Result<DbHandle, String>` calls `Runtime::db_open_tool`.
  - `corvid_db_call(name, handle, sql, params_json) -> reply_json` calls `db_query_tool`, `db_query_rows_tool` or `db_execute_tool`. Native code decodes the reply with the typed decoder every other tool reply uses.

  These are the interpreter's own functions. Path confinement under `[io] root`, parameter binding, the trace events and replay's quarantine of `db_execute` all stay one implementation.
- **Parameters, one rule.** The interpreter turns each `DbParam` into a `DbValue` in `corvid-vm` (`extract_db_params`, keyed by `value_kind`). That rule moves into the runtime as `DbValue::from_param(&serde_json::Value)`, and both engines call it: the interpreter with its value written as JSON, native code with the parameter list it already writes as JSON for a tool call. No second copy of the rule. This is the one change in `corvid-vm`, and the interpreter's answers do not change.
- **The gate.** `native_ability` stops refusing `db_open`, `db_query` and `db_execute`, and keeps refusing `db_query_rows` by name, because it returns `JsonValue` (below). A `DbHandle` is a native type for parameters, locals, returns, `Result` payloads and record fields. Where the interpreter shows or compares one, native code asks the box module, so both engines answer alike. Two handles are equal only when they hold the same connection (`Arc::ptr_eq`, as `corvid-vm/src/value/mod.rs` compares them). A handle is shown as `DbHandle(handle_id: N, path: P)`, written by one function the interpreter's display calls too. Moving that text must not change it: a handle shows no more of its path than it does today. The test compares the shown text, and the `db_open` trace record that replay reads, with today's byte for byte, on both engines.
- **Where the root comes from.** A built program finds `[io] root` from the configuration it carries, by the one rule #1433 adds (`IoToolPolicy::from_environment_or_config`). With no root, `db_open` of a file is the same `Err` on both engines, naming the missing setting. It never falls back to the working directory. A `corvid.toml` that does not parse stops the program, as #1438 makes every loader do. `":memory:"` needs no root.

The interpreter-side changes in `corvid-vm` (the parameter rule and the shown text) were agreed with the session that owns the interpreter, 2026-12-26.

## Alternatives considered

- **A handle number in a runtime table.** This passes an `I64` id and looks the connection up on each call. It is rejected: the connection's lifetime would no longer follow the program's references, so a handle could outlive its connection or leak it, and replay's per-handle quarantine keys on the same `Arc` the interpreter keeps. The `Secret` object pattern already solves this and is tested.
- **Lowering `std:db` onto declared tables.** This would be a different feature. Raw SQL against a file the program chooses is the point of `std:db`.
- **Building `JsonValue` in the same slice.** `JsonValue` is a second opaque type with its own operations (`json_object_*`), so it is its own slice. Until then, `db_query_rows` stays refused by name. That is a real limit: `db_query` answers one `DbResult` per row, which holds counts, not column values, so after slice 1 a built program writes its database and counts rows but reads values only after slice 2.

## The three tiers

- **Backend.** A built program or a built server can keep its own SQLite file beside its declared tables, confined to the same `[io] root` as its files.
- **Interface.** Nothing new. A route that answers from such a database answers as it does on `corvid serve`.
- **AI.** An assistant reaches the database only through declared actions, as today. The effects `db_egress_read`, `db_egress_write` and their approval rules apply in a built program as on the interpreter. Nothing is exposed by default.

## Slices

1. **Slice 1, this one:** the `DbHandle` object, `corvid_db_open` and `corvid_db_call`, the parameter rule lifted into the runtime, the gate widened, and one test that runs the same program on the interpreter and as a built binary. The test covers: a write then a read; parameters of every kind, including text that looks like SQL; a missing root as the same `Err`; a path outside the root as the same `Err`; `":memory:"`; and a replay of the recorded run on both engines. The built server's route runner gets the same calls, with no new code.
2. **Slice 2:** `JsonValue` in native code, then `db_query_rows` and `std:json`'s untyped reading. Filed at the front of its section when slice 1 lands.

## Out of scope

- PostgreSQL through `std:db` (`postgres_open` builds requests only; it opens nothing on either engine).
- How long a built server keeps a connection between requests. Slice 1 checks what `corvid serve` does, and the built server matches it.

## Stability

No program that builds today changes: every program that calls `db_open` is refused by `corvid build` today. The interpreter's answers are unchanged, and the test holds them.

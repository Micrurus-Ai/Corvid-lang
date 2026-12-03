# 2026-12-03: Large values are kept beside the trace

**What shipped (LV-1 of [large values beside the trace](../docs/proposals/large-values-beside-the-trace.md); launch track item 13, AI breadth).**
- **The problem:** a run's trace held every value whole, so a generated image, a recording or a `Bytes` result was base64 inside one JSON line. Every reader parsed all of it: replay, lineage, the OpenTelemetry export and `corvid observe`.
- **Writing:** `append_event_beside`, used by the runtime's trace writer, stores any JSON string longer than 64 KiB once in `<run_id>.values/<sha256>` beside the trace and writes a reference, `{"$corvid_value": "sha256:<hex>", "length": n}`.
  - A value is written under a temporary name and then renamed, so no reader sees half of it.
  - The same value twice in a run, a tool's result returned as the run's result for example, is stored once.
  - Lines with nothing large take the old path unchanged.
- **Reading:** `read_events_from_path` puts each value back after checking its hash and length. Every reader goes through it, so replay's exact matching, differential replay and lineage see the values the run had. A changed or missing value is an error naming the hash, never an empty string.
- **Escaping:** a program value shaped like a reference, or like the escape itself, is wrapped in `{"$corvid_literal": ...}` and unwrapped on reading, so it reads back exactly as written. This has a unit test.
- **Native code** writes and reads through the same functions, so it changed with no code of its own.
- **Tests:**
  - `large_values.rs` unit tests: kept and read back, stored once, values shaped like references, changed and missing values;
  - `crates/corvid-driver/tests/large_trace_values.rs`: a 400 KB tool result leaves a trace file under 20 KB with one stored value, replay returns the identical value with no tool registered, and an altered value is refused naming its hash.

**Next (LV-2):**
- the `traces:` sweep deletes a run's `.values` directory with its `.jsonl` file (today it deletes only `*.jsonl`);
- `corvid replay` names a missing directory.

**Dependency:** `corvid-trace-schema` now depends on `sha2`, which the workspace already builds.

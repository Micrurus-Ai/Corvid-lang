# A call in a built program takes no lock

Readiness item 322.

## What was wrong

Every agent a built program declares calls `corvid_agent_enter` as it begins and `corvid_agent_leave` as it ends. Item 322 put the cost of those calls on the call-depth count: two thread-local reads. Measuring showed most of the cost came from elsewhere. On every call, both functions asked whether the run records a trace, and that question:

- cloned the bridge's `Arc<Runtime>` and the runtime's `Tracer`, which is two counted increments and two decrements;
- locked the trace writer's mutex to see whether its file was open (`JsonlTraceWriter::is_enabled`).

So a call took a lock even when nothing was being traced.

## What changed

- **The writer keeps an `open` flag beside its file.** It is set when the file opens and cleared by `close`, under the lock. `is_enabled` reads the flag and takes no lock. Every caller of `is_enabled` gains, not only agent frames.
- **`BridgeState::with_corvid_runtime`** reads the same runtime `corvid_runtime` hands out (the running parallel arm's, else the bound or the bridge's own) by reference, without a clone.
- **`corvid_agent_enter` asks `recording()`**, which uses both. `corvid_agent_leave` asks the same before it clones a tracer, so it clones one only when a trace is being written.

The depth count is unchanged, with the same limit, the same sentence and the same stop.

## Measured

`fib(37)` is about 78 million agent calls. It was built with `corvid build` against the release runtime, on Apple silicon, 2026-12-25. Each figure is the wall-clock range of 5 runs.

| Runtime | Time |
| --- | --- |
| `main` before the change | 0.55 to 0.64 s |
| With the change | 0.32 to 0.34 s |

That is quicker than the 0.42 to 0.44 s that item 397 measured before the depth count existed. The tracing check was most of the cost even then.

## Alternatives considered

- **Passing the depth along with each call**, as item 322 suggested. Every agent's signature, every call site and every host entry would change, only to save a thread-local read, which now costs less than the call around it.
- **A process-wide flag for "some run is traced".** It would be cheaper again, but it is wrong: a parallel arm's runtime writes to its own buffer, and a built server's requests trace one by one. Each asks its own runtime.

## Tests

- **New: `asking_whether_a_trace_is_kept_waits_on_no_writer`** in `record/writer.rs`. While another holder has the writer's lock, `is_enabled` must answer within 2 seconds. It also checks that a closed trace, and one that could not open, are not kept. It failed on the lock-taking `is_enabled` ("asking waited on the writer's lock") and passes now.
- **Ran and passed:**
  - `cargo test -p corvid-runtime --lib`: 1059 passed.
  - `cdylib_catalog`: 34 passed.
  - `corvid-codegen-cl --test replay_native`: 9 passed.
  - The `traces` parity tests: 7 passed.
  - `an_endless_recursion_stops_alike_on_both_engines`.
  - `cargo check --workspace --all-targets`.
- **Not run:** the whole `corvid-cli` suite (CI runs it), and timings on Linux or Windows.

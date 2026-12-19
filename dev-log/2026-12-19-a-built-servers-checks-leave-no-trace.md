# A built server's checks and probes leave no trace

Follows [a built server's checks are not runs](2026-12-19-a-built-servers-checks-are-not-runs.md), which stopped them being exported. Each such process still wrote a trace file into the traces directory: one per `/readyz` probe.

## Decision

Whoever owns lineage decided that a process that is not a run leaves no trace file: a traces directory holds runs alone, so `corvid replay` and the trace tools never list an empty one, and a probe every few seconds does not fill a disk with files nobody wants. Refusing to write is the design here, not a narrowing.

## What changed

- `trace_directory::remove_run` removes one run: its `.jsonl` trace and its `.values` directory of large values. The sweep now calls it, so the two removals are one.
- `corvid_runtime_shutdown` (`ffi_bridge/state.rs`), for a process marked `not_a_run`, removes its trace once the runtime that writes it is dropped.
- The runtime still opens the trace file at start, before the runner reads which question it was asked. Not opening it at all would need the mode known before the runtime starts; removing it at the end gives the same directory and keeps the start-up path as it is.

## Tested

- `native_routes::a_built_servers_start_up_checks_and_readiness_probes_are_not_runs` (renamed from `..._send_no_run_to_its_collector`) now sends three `/readyz` probes and one request, and holds one `.jsonl` file in the traces directory, the request's, beside one export. With the removal disabled it failed with four files; with it, it passes.
- `corvid-runtime` `trace_directory` unit tests (5), including the sweep's removal of a run's large values, pass through `remove_run`.

## Not tested

- On Windows, removing a trace file another handle still holds: the runtime is dropped first, and Rust opens files shareable for deletion, but no Windows run was made.

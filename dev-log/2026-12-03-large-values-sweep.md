### A run's large values go with it, and a missing directory is named (LV-2)

This was handed over by Desktop after LV-1 (#177), which keeps each trace value over 64 KiB once in `<run_id>.values/<sha256>` beside its trace. [Proposal](../docs/proposals/large-values-beside-the-trace.md).

**Now:**
- **The sweep deletes a run's values with it.** `TraceDirectory`'s sweep deleted only `*.jsonl`, so each old run's `.values` directory, which holds its largest data, stayed forever. Each swept trace's `.values` directory now goes with it. A `.values` directory whose trace is already gone, left by a sweep before this change, goes once it is past `keep:`.
- **A missing directory is one fact, named once.** When a trace refers to large values and its `.values` directory does not exist, every reader, `corvid replay` included, now says which directory is missing and that it travels with the trace. Before, the error named a single missing hash.

**Proof:** `the_sweep_removes_a_runs_large_values_with_it` covers an old run, a fresh run and an orphan; `large_trace_values` now removes the directory and checks the message, from the reader and from a replay; the trace-schema and trace-directory tests pass.

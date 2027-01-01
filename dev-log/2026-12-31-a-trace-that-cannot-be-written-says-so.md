# A trace that cannot be written says so

Readiness item 1109, wider than it was filed: not only a file `CORVID_TRACE_PATH` names, but any trace.

**Decision: a warning, not a refusal.** An empty `CORVID_TRACE_PATH` is refused, because it can only be a mistake. A file that cannot be opened may be a full disk or a folder made read-only since yesterday, and refusing would stop a program that runs today. "A broken tracer must never crash an agent" stays; "and says nothing" goes.

**Said where the file is opened and written** (`record/writer.rs`), which every tracer on both engines goes through, and once for each kind in a process: a server opens a trace for each request.

**Tested.** On Linux: on both engines, a trace that cannot be opened and a disk with no room left (`/dev/full` stands in for it), each said once while the run goes on. **Not tested:** a real disk filling up, and Windows.

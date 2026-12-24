# A served request's trace names its program

**What was weak.** A trace `corvid run` writes names the program it is a run of in its header (`source_path`), so `corvid replay <trace>` needs no `--source`. A trace `corvid serve` writes for a request named none: each request's run opens its own tracer through `Runtime::with_tracer`, which rebuilt the recorder without a source path. Every replay of a served request had to be told the program.

**The change.**
- `Runtime::with_tracer_naming_source(tracer, source)` opens a run's trace whose header names `source`; `with_tracer` is that with none, as before.
- `corvid serve` works out the name once, when it opens the `traces:` directory, with `corvid_driver::source_for_trace`: the one writer `corvid run` uses. Each request's run is opened with it (`RequestTraces::record_run`).
- `TraceDirectory::dir()` says where the runs are written, so the name is the way from there to the source.
- The refusal for a trace that names no program, and the replay chapter of the book, say `corvid serve` names it too.

**Relative, not absolute.** The header holds the way from the traces directory to the source, as `corvid run` writes it, not the full path. A trace then holds no path of the machine that served it, and a project moved or copied with its traces still replays. A served program's traces are often kept outside the project (`location: env("TRACE_DIR")`); the way is still right while both stay where they were, and when the two share no root (another drive) `source_for_trace` writes the full path. One rule for both commands means a reader of a trace never has to know which command wrote it.

**Tested.**
- `serve_request_traces::a_requests_trace_replays_without_being_told_its_program`: serve, call an action, read the header (a relative way ending in `/main.cor`), and replay from a third directory with no `--source`, to the same answer. Seen failing before the change (the header named no program) and passing after.
- The other tests in `serve_request_traces.rs`, `replay_finds_its_program.rs`, and `cargo check --workspace`.

**Not tested here.**
- A built server (`corvid build`) still writes traces that name no program unless `CORVID_TRACE_SOURCE` is set, which only `corvid run --target native` does. That is the native half, left to the session that owns native servers.
- Durable job traces (`corvid_vm::jobs`) also open their tracer with `with_tracer` and name no program; proposed for the readiness list in the pull request, not changed here.
- Windows: run in WSL only.

### Typed stream views pass their Edge check (frontend work order, item 1)

**Why.** `ui.stream("GET /path", renderer)` was built and checked by the compiler and over HTTP, but its browser lifecycle had never been run in a browser. The roadmap and the proposal both said so. The frontend session closed on 2026-12-08 with the check still pending.

**What was done.** `scripts/verify_stream_renderer.py --channel msedge` was run in the hosted browser workflow on `main` at `33ea268c` ([run 47971043469](https://github.com/Micrurus-Ai/Corvid-lang/actions/runs/47971043469)) and passed. It uses the first row while the producer is still running, renders a choice with its text escaped, completes an empty stream, keeps rows and focus after a failure, and checks that cancelling or removing the view closes the connection with no second request.

**No code changed.** The proposal's status and the frontend roadmap now record the run. The widening (routes with inputs, imported renderers) stays an open item.

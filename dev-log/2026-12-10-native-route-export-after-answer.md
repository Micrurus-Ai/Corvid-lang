### A built server answers before its run reaches the collector (native route handlers NR-5)

**Why.** Filed while building NR-3. A program whose `traces:` block declares `export:` sends each run to its collector when the run ends. A compiled run does that at exit, and the built server waited for the route runner to exit before answering. So every answer waited on the collector, and the handler timeout counted that wait, while `corvid serve` answers first and queues the export. The design is in the [proposal](../docs/proposals/native-route-handlers.md), "A run's export after its answer (NR-5)".

**What changed.**

- **The runner says when its answer is complete.** After printing and flushing the answer, `corvid_route_answered` writes `ANSWER_LINE` (`corvid-answered: `) and the answer's length in bytes on standard error. The wrapper renders the line from `corvid_runtime::ffi_bridge::ANSWER_LINE`, so the two cannot drift.
- **The server answers then.** `run_handler` reads both pipes as they are written. Once the answer line has come and that many bytes of standard output have, it answers with them as a success. A runner that exits first is answered by its exit status, as before.
- **The run ends in the background, within bounds.**
  - A reaper waits for the runner for up to `EXPORT_GRACE` (60 s), then stops it, and logs anything the runner wrote after its answer, such as an export that failed.
  - At most `EXPORTS_BOUND` (256) runners end in the background at once. Past that, an answer waits for its own run, so a slow collector slows answers rather than growing the server without limit, and the server's log says so, as serve's export queue reports what it drops.

**Design.**
- The runner re-running itself to export in a detached process was rejected: it would start an unbounded process per request under exactly the load where the collector is slow.
- The server exporting the trace itself was rejected: the OTLP mapping and the collector's credential would need a second copy in the generated server.
- Closing standard output after the answer was rejected: it needs a platform call per operating system, and still tells the server nothing about success.

**Three tiers.** Backend: production answers no longer pay for observability. Frontend: a page's request returns as fast with a collector as without. AI: an assistant calling a deployed route is not slowed by the app's tracing.

**Proof.** `crates/corvid-cli/tests/native_routes.rs`: with a collector that takes three seconds to answer, a built server's `POST /cards` answers in under two seconds, names its run in `Corvid-Run`, and the run still reaches the collector, naming its route.

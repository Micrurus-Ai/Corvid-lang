### A built server's requests are runs named in `Corvid-Run` (native route handlers NR-3)

**Why.** `corvid serve` records each request of a program that declares `traces:` as its own run. The run is rooted at its route, and the answer names it in the `Corvid-Run` header, so a slow save seen in a browser can be found as the run that served it. A compiled program already records one run per process under the declared location, and the built server starts one runner process per request. What was missing: the run did not name its route, the server never learned the run's id, and every runner read the whole trace directory to sweep it.

**What changed.**

- **The runner roots its run at the route.** `corvid_route_select` records the `route.request` host event serve records, `{"method", "route"}`, so `corvid trace lineage` roots the run at `POST /cards`.
- **The runner announces its run.** It writes a line on standard error, `RUN_LINE` (`corvid-run: `) and the run's id. The runtime creates the run, so it names it; the wrapper reads that line and leaves it out of what it logs.
- **The wrapper names the run.** Every answer to a route carries `Corvid-Run`, including a refused request's 400, a failure's 500 and a timeout's 504. For a timeout, the wrapper reads the announced line after it stops the runner.
- **One copy of the runner's signals.** The wrapper used to hard-code the 400 exit status `3`. It now renders it, and the run line, from `corvid_runtime::ffi_bridge::{BAD_REQUEST_EXIT, RUN_LINE}`, so the two cannot drift.

**Found and strengthened.**

- **A compiled run swept the traces directory every time it started.** That cost grows with every run kept, and a built server starts one run per request, as a job worker starts one per job. `TraceDirectory::sweep_when_due` now sweeps at most once an hour, using a marker file's time. `corvid serve` keeps its own hourly sweep.
- **Filed:** a built server's answer waits for its run's export. With `export:`, a compiled run sends its trace at exit, and the server waits for the exit before answering. Serve queues the export after answering instead. This is on the roadmap with what stronger looks like.

**Design.**
- The run id travels from the runner to the server, rather than the server choosing it, so ids keep one format and one generator (`fresh_run_id`).
- Standard error rather than standard output carries it, because standard output is the answer's body and a crashed runner still announced its run first.

**Three tiers.** Backend: a production request is a run with a lineage, as in development. Frontend: the browser sees the same `Corvid-Run` header from either server. AI: an assistant that hit a slow route can name the run to look up.

**Proof.**
- `crates/corvid-cli/tests/native_routes.rs`: a built server records each request as its own run, names it in `Corvid-Run` (a 400 too), and its lineage is rooted at `POST /cards`.
- `corvid-runtime` `trace_directory`: a second run within the hour does not sweep, and one an hour later does.

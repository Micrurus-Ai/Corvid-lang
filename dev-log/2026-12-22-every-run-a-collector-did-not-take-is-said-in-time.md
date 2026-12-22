# Every run a collector did not take is said in time

Readiness item 277, issue #1149.

**What was seen.** A one-off run of the command-line tests on Windows failed `a_run_that_could_not_be_exported_is_logged_for_every_request_on_both_servers`: under `corvid serve`, four of six "could not export the run" lines reached the log within the test's ten seconds. The program sends each run to a collector at a port nothing listens on. Linux and macOS see six.

**Cause.** Two things together, both read from the code and the second reproduced on Linux.

1. `corvid serve` does not run a request in a process of its own (the test's module comment said it did; it is corrected). It queues each finished run (`serve_cmd/request_traces.rs`, `ExportQueue`) and one task sent the queue's runs one at a time, each awaited before the next.
2. The exporter's client (`otel_export::OtelHttpExporter`) had a ten-second bound on the whole send and none on the connect. On Windows a connect to a closed local port is refused only after the system retries the attempt, so each run took that long to fail, one after another, and six did not fit in ten seconds. A collector that drops connections instead of refusing them held each run for the full ten seconds.

The second hypothesis in the issue, a run lost because its process ends before its export fails, does not hold: `corvid serve`'s server process outlives the request and its queue worker says every run in turn, and a built server's runner sends its run from its `atexit` handler and waits for it (`run_export::export_run_from_exit`), while the built server answers before that (`a_built_server_answers_before_its_run_reaches_a_slow_collector`). The runs were late, not lost.

**Reproduced on Linux.** The new test's collector is a listener whose backlog is filled with connections it never accepts, so a connect to it neither succeeds nor is refused, as a closed port on Windows behaves while it retries. Before the fix, `corvid serve` had said none of six runs seven seconds after the last answer (`left: 0, right: 6`).

**What changed.**

- `OtelExporterConfig` gains `connect_timeout_ms`, two seconds by default (`COLLECTOR_CONNECT_TIMEOUT`), set on the client alongside the ten-second bound. Two seconds lets a connect whose first attempt is lost be sent again (Linux sends it again after one second) and is about what Windows takes to refuse a closed port. Every exporter is built there, so `corvid serve`, a built server's runners and a compiled program all have it.
- `corvid serve` takes runs from its queue in order and sends up to eight at once (`EXPORTS_AT_ONCE`), so one unreachable collector no longer makes each run wait for the ones before it. The queue is still 256; draining at stop waits for the runs in flight.
- The existing test waits for the connect bound plus five seconds of slack instead of a fixed ten, and both tests take the bound from the runtime's constant.
- The observability guide says both bounds and that sends run eight at a time.

**Why not only lengthen the test's wait.** The wait would have had to grow with the number of runs, and a server whose collector is down would still say its failures one by one, many seconds late. A bounded connect and parallel sends make "each run is said within the bound of its answer" something the code guarantees, which the test now holds.

**Tested (WSL Linux).**

- `cargo test -p corvid-cli --test what_a_request_says_reaches_the_servers_log`: the new test failed before the fix (`corvid serve` said 0 of 6 within seven seconds) and passes after, on both servers; the existing test passes.
- `cargo test -p corvid-cli --test serve_request_traces` (runs reach a collector, its credential, refusals at start).
- `cargo test -p corvid-cli --test native_routes -- collector` (one test: a built server answers before a slow collector).
- `cargo test -p corvid-runtime --lib -- otel run_export` (13 tests).
- `cargo check --workspace --tests`.

**Not tested.** Windows: no Windows machine here. The nightly Windows workflow from #1148 runs every command-line test there. The built server half of the new test did not run before the fix, since the `corvid serve` half failed first.

# 2026-12-02: A compiled program records runs only where it says

A compiled Corvid binary now follows the program's `traces:` declaration, as `corvid serve` does:

- `traces:` with a `location:` and `keep:` records each run there and deletes traces older than `keep:`.
- `traces: none`, or no `traces:` at all, records nothing. Before, a binary always wrote to `target/trace` in whatever directory it was started from.
- If the location names an environment variable that is not set, the program stops and names it.

`corvid run` still records under your project's `target/trace`. To capture one run anywhere, set `CORVID_TRACE_PATH`; to turn recording off, set `CORVID_TRACE_DISABLE=1`.

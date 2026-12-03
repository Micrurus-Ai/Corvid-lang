# 2026-12-03: Serve tests bind their own port

**Found:** CI failed on #180, a docs-only PR, in `a_durable_run_that_fails_to_run_is_retried_as_its_retry_says`.
- The request reached a server whose `sort_ticket` has no `divisor`, but the test's own program has one.
- The serve tests pick a free port, free it, and then start `corvid serve` on it. Under `cargo test`, tests run as threads of one process, so another test can take that port in between, and a health check then passes against the wrong server.

**Fixed at the cause:**
- `corvid serve` prints the address it actually bound, so `--listen 127.0.0.1:0` reports the port the operating system chose. For any other port, the line is unchanged.
- `serve_support::serve_on_its_own_port` starts serve on port 0, reads the port back from that line, and keeps draining the output.
- The durable-run tests use it, including across their restarts, where each restart now gets a fresh port.

**Filed:** 15 other serve test files still choose their port first. The roadmap item lists how to find them, and each moves to the helper.

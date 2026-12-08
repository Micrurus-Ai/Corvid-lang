### A Decimal or time failure inside a library returns to its host (LF-3c)

Native code computes `Decimal` and the time types through runtime entry points, and an entry point whose operation fails (a division by zero, a duration past its range) called `runtime_trap`, which exits. Inside a library call that ended the host. It now returns `CORVID_CALL_RUNTIME_ERROR` with the runtime's message, and the next call works.

**How:**
- The outage plan counts operations on `Decimal`, `Duration`, `Instant` and `ZonedTime` as able to fail in a library build.
- The expansion hoists each into its own `let` with the slot test after it.
- The runtime cannot tell whether a test follows a given call, so compiled code tells it: lowering sets the exported byte `corvid_runtime_may_hold` around a hoisted operation that is not a call, and clears it after.
- `held_or_trap` holds the failure and returns a placeholder (`Decimal::ZERO`, `Duration::ZERO`, the Unix epoch) only while that byte is set and the call came from the catalog; the placeholder is never read, since the test unwinds first. Anywhere else, including an operation inside a lambda that the expansion cannot hoist, it stops with the same message as before.

**Proof:** `a_decimal_or_time_failure_inside_a_library_returns_a_runtime_error`: `(10.00 * 3) / 0` and `9223372036854775807 * 30 seconds` each return the error, then `7.50` and `61` come back on the next calls. `cdylib_catalog`, native parity, and the runtime and native codegen unit tests pass.

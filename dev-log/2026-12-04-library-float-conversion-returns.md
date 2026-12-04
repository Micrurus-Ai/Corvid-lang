### A Float outside Int range inside a library returns to its host (LF-3c, first part)

Converting a Float to an Int (`to_int`, `floor`, `ceil`, `round`) traps on NaN, infinity or a value outside Int range. Inside a library call that ended the host. It now returns `CORVID_CALL_RUNTIME_ERROR` with `expected a finite Float within Int range`, the message a program stops with, and the next call works.

**How:** as for integer arithmetic (LF-3a). `OutagePlan::traps` counts these conversions in a library build, the expansion hoists each with the slot test after it, and a hoisted conversion's failure block calls `corvid_library_arithmetic_failed(4)`. It then converts 0.0 instead, since Cranelift's `fcvt_to_sint` itself traps on a value outside Int range, and the test unwinds before the result is used.

**Proof:** `a_float_outside_int_range_inside_a_library_returns_a_runtime_error` converts `1e300 * 1000.0` and then `1.5 * 1000.0`; the first returns the error, the second `1501`. Only an out-of-range value is tested; NaN and infinity take the same path through the same range check.

**Still trapping (the rest of LF-3c):** refinements, the runtime's Decimal, time and text stops, and an index assignment.

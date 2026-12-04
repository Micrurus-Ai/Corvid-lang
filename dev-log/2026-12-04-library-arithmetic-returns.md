### Integer arithmetic failing inside a library returns to its host (LF-3a)

An overflow or a division by zero inside an agent a host called through a library trapped and ended the host. It now returns `CORVID_CALL_RUNTIME_ERROR` naming the failure, and the next call works ([design](../docs/proposals/library-failures-return.md#lf-3-in-detail-a-trap-inside-a-library)).

**Now:**
- `OutagePlan::traps` counts integer `+ - * / %` and unary `-` as something that can fail in a library build, so an agent with one unwinds to its caller like one that calls a failing tool.
- The expansion hoists each into its own `let`, followed by the slot test, so no value computed from a failed operation is used.
- Lowering knows an operation was hoisted because it arrives wrapped in `Checked`. Only then does its failure block call `corvid_library_arithmetic_failed(kind)` and go on, dividing by 1 so the hardware never faults. An operation the expansion cannot hoist, in a lambda or a `match` arm, still traps.
- Outside a call through the catalog, the handler stops the program as before.

**Found on the way:** the slot test was a call into the runtime that took the slot's lock. A library loop with four integer operations ran at 18.9 ns per iteration against the binary's 3.2 (+489%). The slot now has a one-byte mirror, the exported `corvid_outage_flag`, which the slot's lock guard writes whenever it is released. Compiled code tests it with one load, and the library loop runs at 3.23 ns, the binary's speed. Every native `try` gets the same cheaper test.

**Still trapping (LF-3b, on the roadmap):** a list index out of bounds, a refinement, an unmatched `match`, the runtime's Decimal and time stops, Float out of Int range, and the positions the expansion cannot hoist from (LF-4).

**Proof:** `an_arithmetic_failure_inside_a_library_returns_a_runtime_error` (an overflow and a division by zero, each followed by a successful call), `library_arithmetic_cost` (ignored benchmark, both tiers' totals equal), native parity (306), `cdylib_catalog` (15), native replay (8) and the runtime unit tests (644).

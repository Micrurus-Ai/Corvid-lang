# Sizing the list-method loop's result: measured, not built

**What.** The roadmap's next step for the loop native code writes for `map`, `filter` and `fold` was to size the result list once instead of growing it, which needs a new IR form for an empty list with room. Before building that form, both remaining allocation and copying costs were measured with switches that existed only for the measurement and are not committed.

**Measured.** 2026-12-18, Apple M3, release build of the compiler, the same program as [the earlier steps](2026-12-17-list-method-loop-inlines-its-lambda.md): 100,000 numbers; 3,000 rounds of map, filter and fold; every build gives 300006000. Ten runs each, wall-clock for the whole process.

| Build | Fastest | Slowest | Typical |
| --- | --- | --- | --- |
| Integer helpers | 0.76 s | 0.78 s | 0.77 s |
| Loop as on `main` | 0.95 s | 1.08 s | 0.96 s |
| Loop, every empty list given room for 100,000 | 0.99 s | 1.11 s | 1.00 s |
| Loop, the `for` not taking its snapshot | 0.88 s | 1.00 s | 0.99 s |

A sample of the loop build (macOS `sample`, one second) puts most of the time in the three loop bodies themselves, with copying (`memmove`) about a tenth: the `for`'s snapshot and the list growing. With room given up front the growth copies go, but zeroing the larger block (`bzero`) takes their place. Skipping the snapshot is about 3%, inside the spread between runs.

**Decided.** Neither change is built: a new IR form and a second rule for when a `for` may skip its snapshot are not worth a gain that does not show above the noise. The roadmap item now says so and names where the rest of the gap is: the per-item code (about 16 instructions for `map`, with the in-place append), against helpers built by clang. The checked multiply and remainder are the first place to look.

**Tested.** The three measured builds give the same answer as the helpers. No code changed.

**Not tested.** Linux, and lists of other sizes.

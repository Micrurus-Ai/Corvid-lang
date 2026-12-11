# 2026-12-10: the proof matrix's examples are compiled

26 of the 29 examples in the [proof matrix](../docs/reference/inventions.md) are now compiled by a test on every change.

Two were wrong and are corrected:

- The standard library is imported as `import "std:time" use ...`, not `import "./std/time"`.
- A route cannot return a `Secret`; the Contract Closure example now returns a `String`.

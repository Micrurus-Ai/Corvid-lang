# 2026-12-01: A function bound at the REPL prompt is kept for later turns

`double = fn (x: Int) -> x * 2` at the `corvid repl` prompt now stays available on the next turn, typed `(Int) -> Int`, so `[1, 2, 3].map(double)` works on a later line.

- Annotate the lambda's parameters. Without them its type is unknown, and the REPL asks for them instead of keeping it.
- A function is kept only when it uses built-in operations alone: arithmetic, comparisons, built-in methods, field reads, other lambdas and calls of functions it was given. One that calls a tool, prompt, agent or other declaration is not kept, and the REPL names the call. A later turn checks only its own code, so it would not see that call's effects, approvals or cost. Carrying those functions is planned.

# 2026-12-02: A parallel arm is never cancelled past a tool it reaches through a lambda

**What changed.** `parallel_profile` had two modes:
- **Undo** walked inside fan-out bodies, lambdas and `atomic:` blocks, and counted anything it could not see as irreversible.
- **Scheduling** did neither. So a `parallel:` arm that reached an irreversible tool through a lambda (`write = fn (n: Int) -> do_write(n)`) or a `parallel for` body was counted reversible, and its group could cancel it after the irreversible call.

Scheduling now uses the same walk as undo. There is one walk, with no mode:
- An arm whose reversibility the walk cannot show is never cancelled part way; it runs to completion.
- A fan-out item's cost, which the interpreter reads from the same walk, now includes what the body's lambdas and nested fan-outs reach.
- The statement match is exhaustive: a statement kind added later is a compile error here, not silently "unseen".

**Tests:**
- An arm reaching an irreversible tool through a lambda, and one reaching it through a fan-out, are irreversible, while a plain read stays reversible (`parallel_profile.rs`).
- The interpreter's 299 tests, the native parallel parity tests and the undo tests pass unchanged.

**Found.** An `atomic:` block cannot hold a tool call (E0605), so it was never a path to an irreversible tool. The roadmap note now says so.

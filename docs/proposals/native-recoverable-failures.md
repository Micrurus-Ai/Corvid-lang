# `try ... else` in native code (recoverable failures TE-3)

**Status:** TE-3a to TE-3d built 2026-11-27, TE-3e (`timeout`) on 2026-11-28. `match` arms widened the same day and guards on 2026-11-28 (`outage_lift.rs`). Lambdas (TE-3f) and `parallel:` arms (TE-3g) widened on 2026-12-08. No grammar change: `try ... else` is already parsed, checked and run by the interpreter (TE-1, TE-2). This slice makes compiled code mean the same thing.
**Owner:** backend (Claude Code, Mac session).
**Roadmap:** `try ... else` TE-3 in [backend-ai-roadmap](../backend-ai-roadmap.md); parent proposal [recoverable failures](recoverable-failures.md).

## The problem

A native build refuses `try ... else` by name. The reason is not in the lowering of the form: compiled code has no way for a failure to come back. Every runtime entry point that meets a failure prints the message and calls `exit(1)`:

- `corvid_runtime_call`, which carries tool and connector calls, exits when the call fails, and when a tool's answer does not decode;
- prompts exit when the model call fails or its reply never fits after the repair attempts;
- table and database operations exit on a failed statement.

So a compiled program that should show "Search unavailable" stops instead, and the same program behaves differently on the two tiers.

## The design, in a realistic program

```corvid
table Shelf:
    key shelf: Int
    owner: String
    title: String

tool lookup_cover(isbn: String) -> String

agent cover_for(isbn: String) -> String:
    return lookup_cover(isbn)

agent shelf_titles(owner: String) -> List<String>:
    return [s.title for s in Shelf.where(fn (s) -> s.owner == owner)]

agent page(owner: String, isbn: String) -> String:
    titles = try shelf_titles(owner) else []
    cover = try cover_for(isbn) retry 2 else "no-cover.png"
    return cover + " " + titles.to_json()
```

The source is unchanged. What changes is that the native binary catches the outage two calls down (`lookup_cover` inside `cover_for`, the table read inside `shelf_titles`) exactly where the interpreter does, with the same rule.

## How an outage travels

1. **One rule decides what an outage is.** A runtime entry point that fails classifies its `RuntimeError` with `RuntimeError::is_outage`, the function the interpreter's `try` uses. A failure that is not an outage (a bug, a denied approval, a budget, a replay divergence) still stops the program with the same message as today. Nothing new can be caught.
2. **An outage is held, not printed.** On an outage the entry point stores the error in the runtime's pending-outage slot, and returns a status. It also returns zero bits for its result: NULL for a reference, which `corvid_release` already accepts, and 0 for a scalar.
3. **Only code that can fail checks.** Native lowering computes, over the program's call graph, which agents can reach a tool, a prompt, a table operation or a connector. An agent can fail if its body makes such a call, or calls an agent that can fail; the computation runs to a fixed point, so recursion is handled. After each call that can fail, the compiler emits one test of the pending slot. Pure code, and calls that cannot fail, get no test and run as fast as today. The IR carries no per-call effect summary, so this pass computes it, and a test holds it to the effect checker's view of the same program.
4. **Unwinding is an early return.** When the test finds an outage outside any `try` in the function, the function leaves the way `return` does: every owned local is released by the scope-exit drops the ownership pass already places, and it returns zero bits. Its caller checks in turn. There is no `longjmp` and no stack scanning, so the reference counts stay exact and the collector's trial deletion stays sound.
5. **`try` takes it.** Inside `try X else Y`, the test after `X` takes the pending error, clears the slot and evaluates `Y`. With `retry N`, an outage re-runs `X` up to `N` times, as the interpreter does, before the fallback.
6. **Nothing caught it.** If an outage reaches the generated `main`, it prints `corvid: <message>` and exits 1, which is the message and status a compiled program gives today. A program with no `try` behaves exactly as before.

### Recording and replay

The interpreter records a caught failure like the failure it replaces, so a replay takes the same fallback. The native entry points record through the same `Runtime` methods (tool calls already write their trace events there), and the held error carries its `outage` flag into `RuntimeError::Recorded` on replay. A replayed native run therefore takes the same branch as the recorded one. A parity test records on one tier and replays on the other.

## Alternatives considered

- **`setjmp`/`longjmp` to the nearest `try`.** It needs no per-call checks, but it skips the drops of every frame it jumps over. Those values leak, and because the collector treats a leaked count as an outside reference, it can never free them. Refused: exact reference counts are what make native memory correct.
- **Return a status from every compiled function.** That changes every native signature, the C ABI and every call site, for code that can never fail. The pending slot costs nothing where the call graph shows no outage is possible.
- **Catch only what appears directly inside the `try` expression.** Simpler, but `try helper() else ...`, the common case, would still stop the program, and the tiers would disagree. Refused as the design. It is also not offered as a temporary narrowing, because the full form is no larger to build.

## Across the tiers

- **Backend:** a compiled server or worker degrades instead of exiting, with the same rule the interpreter uses, so moving a program to native never changes which failures it survives.
- **Frontend:** a screen whose loader is compiled shows its fallback. The form's meaning does not depend on the tier the code runs on.
- **AI:** an assistant's tool call through a compiled action gets the declared fallback instead of an aborted run, and the trace records which failure was caught, so a person can see why the fallback appeared.

## Slices

- [x] TE-3a. The pending-outage slot and its status, in `corvid_runtime_call` (tools and connectors without `on failure`), classified by `RuntimeError::is_outage`. A failure that is not an outage keeps today's message and exit. Built 2026-11-27, in `ffi_bridge/outage.rs`. Holding is turned on only by a program with a `try` that catches natively, so every other program stops at the failing call exactly as before.
- [x] TE-3b. The compiler emits a test of the slot after each call that can fail, and unwinds through compiled agents by the early-return path. `try X else Y` and `try X retry N else Y` are lowered natively, and the native refusal is removed. Parity tests cover:
  - a tool outage two agent calls deep;
  - a fallback that itself calls a tool;
  - a non-outage that still stops the program;
  - no leak under the leak detector;
  - no change to a program without `try`.

  Built 2026-11-27. `outage_plan.rs` decides which calls can fail and which `try` forms native code catches exactly; native lowering and the tier picker both ask it. The expansion that turns each into ordinary `return`, `continue` and `break` is `dup_drop/outage.rs`, in the pass that already exposed `?` to ownership analysis. A test holds the expansion and the plan together.

  Narrowed: a `try` that can reach a failing call inside a `match` arm, a guard, a lambda, or a `parallel` or `approve` statement runs on the interpreter, refused by name, because the IR has no statement form there to unwind through. A call in those positions is checked by stopping the program, as native code always did.
- [x] TE-3c. Prompts report outages through the same slot. Built 2026-11-27. Table operations are not native yet (B09 P6); they will use the same slot when they are.
- [x] TE-3d. Record and replay, with a cross-tier replay test. Proved 2026-11-27 in `replay_native.rs`; it needed no code, because a replayed failure carries its `outage` flag into the pending slot.

- [x] TE-3f (built 2026-12-08). A `try` that can reach a failing call inside a lambda. Written 2026-12-08, from library failures LF-4b, which built the mechanism for libraries.
  - **The lambda's body is lifted.** When a program catches outages natively, a lambda body that can raise one is lifted into an agent taking the lambda's parameters and the locals it captures (the arm lifter's `free_locals`), and the body becomes a checked call of that agent, so its outage unwinds through the agent's returns and is left in the slot for the caller.
  - **The slot is tested where the lambda ran.** A call through a closure, and a native list method that runs one (`map`, `filter`, `any`, `all`, `fold`), counts as a call that can fail when the program has a lifted lambda, so the expansion tests the slot after it and the `try` around it catches.
  - **A later item never runs after a failure.** The native list helpers call the callback for every item, where the interpreter stops at the first failure. So a lifted lambda first tests the slot, and returns at once while a failure is held: no later item's tool or prompt runs. This also closes a gap LF-4b left in libraries, where a later item could do work before its first test.
  - **Alternatives considered.** Teaching the C list helpers to stop on a held failure: a second copy of "stop on failure" in each helper, and closures called directly would still need the test. Refusing as today: a `try` around `items.map(fn (x) -> lookup(x))` is the ordinary way to write a fallback, so the refusal pushes common programs to the interpreter.
  - **Across the tiers.** Backend: the same `try` catches on both tiers. Frontend and AI: unchanged.
  - As built: the lifter lifts a lambda that can raise an outage in any program with a `try` (asked before lifting, since a `try` that reaches an unlifted lambda does not yet catch natively); the plan's `closures_can_fail` holds in a library or a program with a lifted lambda, and `runs_failing_callback` marks the list methods the expansion tests after; the plan reads a lifted lambda's checked call as hoisted, so a `try` around it catches natively; and a lifted lambda's function returns zero at once while a failure is held. Tests in `parity/outages.rs`: a `try` around `map` and around an agent calling a closure, both under the leak detector, and `no_later_item_runs_after_a_lambda_failed`, whose trace holds one call of the failing tool (three without the check, which was confirmed by removing it).

- [x] TE-3g (built 2026-12-08). A `try` that can reach a failing call in an arm of a `parallel:` block. Each arm is one call of the agent it was lifted into (native parallel arms NP-3c), and the runtime raises the first failed arm's outage in the running agent's slot at the join, which the expansion already tested; only the plan still read an arm's call as unhoisted and refused the `try`. It now reads each arm as a hoisted call, blocked only if its agent is. Test: `an_outage_in_a_parallel_arm_is_caught_by_the_try_around_its_agent`, refused natively before the change (confirmed by reverting it). With TE-3f, every `try` the interpreter catches is caught natively, apart from a call in an `atomic` block.

## `try ... timeout` (TE-3e, 2026-11-28)

The interpreter wraps each attempt in `tokio::time::timeout`, so a timeout fires only where the attempt waits: at a tool, connector or prompt call. Pure computation between calls is never interrupted. Native code gets the same rule from a deadline instead of a cancellation point:

- At the top of each attempt, the expanded loop sets a deadline `timeout` milliseconds ahead (`corvid_deadline_begin`, which returns the deadline it replaces). After the attempt, on every path out of it, the deadline is put back (`corvid_deadline_end`), so a nested `try` with its own timeout keeps the nearer one, and the outer one returns when it ends.
- `corvid_runtime_call` and the prompt bridge run their call under the remaining time. A call that starts after the deadline, or does not finish before it, fails with `timed out after <ms>ms`, an outage, held like any other. The `try` retries the attempt or takes its fallback; with neither, the outage unwinds on, as on the interpreter.

`?` inside a timed attempt returns from the agent from inside it, so the expansion ends the deadline of every timed attempt around it, in that agent, before its `return` (first built refused by name, widened the same day).

Nested tries: on the interpreter an outer `try`'s timeout belongs to the outer `try`, since it cancels everything inside it. Natively, each deadline records which deadline sets its time (its own, or a nearer outer one), and a held timeout records that owner. Each `try` reads the deadline depth when it starts and catches a timeout only when its owner is at that depth or deeper (`corvid_outage_pending_for`); anything else it leaves held, and a test after its loop passes it on. First built narrowed (nested timed tries refused by name), then widened the same day.

A call given up on is not cut off midway, on either tier: its blocking work finishes in the background. Native shutdown waits for such calls before tearing the runtime down, which before this would abort the program.

Alternatives considered:
- A timer thread that interrupts the program cannot stop compiled code at a safe point, and would leave the reference counts of the interrupted frame wrong.
- Checking the clock after every statement costs time in every loop, and still could not stop a call that is waiting.

## Not in scope

- The fallback naming which failure happened (`else (failure) -> ...`). That waits on the failure value's type, as on the interpreter.

### Untrusted values: methods work, and a branch cannot choose a dangerous call (tainted methods TM-1)

A value from an untrusted source (`Tainted<T>`) could be passed along and little else. A built-in method on one was "unknown method", and it could not decide a branch. So ordinary handling of untrusted text needed `trusted(page).trim()`, which spends the one reviewable trust boundary on calls that have nothing to do with trust. [Design](../docs/proposals/tainted-methods.md).

**What changed, in the checker (both tiers):**
- **A built-in method on `Tainted<T>` is the method on `T`, and its result is tainted.** A tainted argument taints the result too. This is the operator rule, extended to methods.
- **An untrusted `Bool` decides an `if` or a `while`**, and a `for` runs over an untrusted list.
- **A call that needs approval inside what untrusted data chose is a compile error** (`E0119`). The existing rule stopped untrusted content from choosing a dangerous call's arguments. It did not stop it from choosing whether the call runs: `if page.contains("urgent"): pay(boss, 5000.0)` has only trusted arguments. Now the two halves read as one sentence: untrusted content cannot choose a dangerous call's arguments, and cannot choose whether it runs.

**Decisions:**
- **Both halves ship together** (decided with the owner 2026-12-05). The first draft kept conditions refused. That would have put `trusted(...)` on every branch over input, the noise this slice removes; allowing conditions with no guard would have opened the hole above.
- **An early exit carries the influence.** After a branch chosen by untrusted data that can `return`, `break` or `continue`, the rest of the agent is treated as chosen by untrusted data. Without this the rule is bypassed by inverting the condition. The scope is deliberately wide (the rest of the agent, not the rest of the block): leaving an enclosing block does not undo a `return` that already decided whether the code below runs.
- **It follows calls.** An agent called from such a branch is refused when it can reach an approval-requiring call, itself or through other agents. The check reads the declarations, so it does not depend on the order agents are checked in.
- **Values assigned in the branch are not tainted.** The page can select among values the author wrote, one bit, and cannot write one. The dangerous-call rule is where that bit is stopped.
- **`trusted(...)` stays the only way out**, on the value or on the condition. No method returns the plain value.

**Found and fixed, older than this slice: a hole in the injection defense.** The variable of a `for` over a `Tainted<List<T>>` had no type at all (the checker's loop rule matched a plain `List` and gave anything else an unknown type). An unknown type passes every check, so `for page in fetch_pages(url): pay(page, 100.0)` compiled: untrusted text reached a dangerous call's argument. A loop over a grounded list lost its sources the same way. The variable now carries the list's wrapper, and a test that tried exactly that program is refused with the argument rule. This was found only because the new test asserted that such a loop was refused, and it was not.

**Narrowed, each refused and on the roadmap:**
- An untrusted value as the subject of a `match` (it chooses what runs and needs the same guard: TM-3).
- Methods that change their receiver (`append`, `sort`, `reverse`) on an untrusted list.

**Proof:**
- Checker tests: a method chain keeps the taint and cannot reach a dangerous call's arguments; every built-in method on every receiver kind either taints its result or is refused (a table walk, so a new method cannot be left out); a dangerous call is refused in the branch, its `else`, a loop and a nested plain branch; after an early `return`, through an enclosing block, and after a `continue`; in the body of a `for` over an untrusted list and after such a loop that can return; through one helper agent and through two; `trusted(...)` on the condition is accepted; the mark does not leak into the next agent.
- An interpreter run trims, upper-cases and measures untrusted text, branches on it, and returns it through `trusted(...)`.

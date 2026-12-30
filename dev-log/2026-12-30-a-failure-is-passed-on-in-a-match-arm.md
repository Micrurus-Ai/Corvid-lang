# A failure is passed on in a match arm

Readiness 782. Native code refused `?` in a `match` arm and in a branch of `a if condition else b`, while the interpreter ran it.

## Why not lower `?` where it stands

`?` lowers as an early return, which lets go of the temporaries on the list released at return. Allowing it in an arm gave the right answers, but the leak detector found a value held on the way out. Outside an arm the ownership pass's expansion moves each `?` into a statement of its own, and the ownership pass lets go of every name the agent holds before that return. Inside an arm, an expression, it cannot: an arm runs only when it is chosen.

## What changed

The lifter (`outage_lift`) rewrites a `match` whose arms pass a failure on:

```
r = match found:                        r = (match found:
    Some(t) -> Ok(parsed(t)? * 2)   =>       Some(t) -> lifted(t)      # returns Ok(Ok(parsed(t)? * 2))
    None -> Ok(0)                            None -> Ok(Ok(0)))?
```

An arm holding `?` becomes a call of a function returning `Ok(arm)` (`Some(arm)` in an agent returning an `Option`), where the arm's `?` sits in a `return`, a statement. Every other arm gives `Ok(its value)`. One `?` on the `match` passes the failure on, outside every arm, where the expansion makes it a statement like any other. The lifted function's failure has the agent's own error type, since the checker requires `?` to pass on the type the agent returns.

A `?` in a guard decides which arm runs, so it cannot wait until after the `match`. It is left in place and refused by name; filed as 784.

## Tested

On macOS:
- Four parity tests, comparing the interpreter's answer with a built binary's and counting allocations: an arm whose failure ends its agent while text is held around it; `?` in both branches of a choice written inside a larger expression; `?` on an `Option` in an agent returning an `Option`; and `?` in an arm of a `match` written in an arm. All fail before the change.
- A new CLI test builds a library and calls it through `corvid_call_agent`, comparing with `corvid run`; it failed on the version that swallowed the failure and on the version that refused it.
- The refusal tests now provoke the refusal with a `?` in a guard (the driver), and with a `match` on a list in one side of a `match` on a `Bool` (the code generator); nothing a branch of `a if condition else b` can hold on its line is refused any more.
- The whole native code generation suite and the driver's library tests pass.

## Not tested

Windows and Linux, which CI runs.

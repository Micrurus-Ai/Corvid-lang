# A library no longer swallows a failure passed on in a match arm

Found while widening 780. A built library gave a different answer from the interpreter, with no refusal and no error.

## What was wrong

A library lifts every `match` arm and guard that can fail into an agent of its own, so a failure unwinds to the host by ordinary returns (`outage_lift`). An arm holding `?` can fail, so it was lifted. But `?` returns from the agent it is written in, and in the lifted agent that is the lifted agent. So in

```
agent named(text: String) -> Result<Int, String>:
    r = match Some(text):
        Some(t) -> Ok(parsed(t)? * 2)
        None -> Ok(0)
    return Ok(7)
```

`named("")` returned `Ok(7)` from the library and `Err("empty")` from `corvid run`, checked by calling the built library from C. An arm whose value is not a `Result` was refused, since there the lifted agent cannot return the failure at all. A program lifts an arm only for other reasons (a failing call where a `try` must see it, a grounded number), but the same lift would have done the same there.

## What changed

The lifter never lifts an arm or guard holding a `?` that belongs to its agent: one outside any function written in place. `?` inside a lambda is its own and is refused by the interpreter anyway; a `parallel:` arm with `?` is refused by the type checker. Native code then refuses the arm by name ("passes a failure on with `?`"), in a library as in a program. Refuse, never degrade: running it properly is 782.

## Tested

On macOS:
- A new test builds the program above as a library and expects the refusal naming the `?`. It fails before the change: the library built.
- The whole native code generation suite and the driver's library tests pass.

## Not tested

Windows and Linux, which CI runs. A library that relied on the old behaviour now stops building; none of the repository's examples or tests does.

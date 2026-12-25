# A library refuses a `Float` that is not finite

A built library's exported function now refuses a `Float` argument that is NaN or an infinity, before the agent runs.

```corvid
pub extern "c"
agent scale(amount: Float, by: Float) -> Float:
    return amount * by
```

A host that calls `scale(NAN, 2.0)` gets `0.0` back, and `corvid_last_failure` reports a runtime error:

```text
corvid: the host passed NaN as `amount` of `scale`; a Corvid `Float` is always a finite number, so the agent did not run
```

The same is said for "positive infinity" and "negative infinity". The host keeps running, and the next call with finite numbers works as before.

Why: every `Float` a Corvid program computes is a finite number, because an operation with no finite answer stops the run. A raw `double` from a host was the one way NaN or an infinity could get in. Arguments that arrive as JSON (a request body, a JSON call) were already safe, since JSON has no NaN or infinity.

# A secret a tool returns is never recorded

This page is the record the next release's notes copy under "Security". It is not a release's notes by itself.

## What was wrong

A program's own tool, or an imported Python function, can be declared to return a `Secret`, or a type that holds one:

```corvid
import python "./vault" as vault effects: pure:
    fn login() -> Login

type Login:
    name: String
    password: Secret
```

Such a call fails when the answer holds a secret, because JSON cannot make a `Secret`. The trace of the failed call held the whole answer, with the secret in plain text. `corvid run` and `corvid serve` were both affected. A built program was not: `corvid build` refuses such a call.

## What changed

- The trace, a durable job's journal and the record of a request held for approval no longer hold what the tool sent. They hold the failure.
- The error says what was expected and where, and does not quote the answer.
- An answer that fits, such as `None` for `Option<Secret>`, still works. The trace holds the fields the type names. A field the type does not name is left out.
- For a tool whose type can hold a `Secret`, an answer that does not fit now counts as a failure for the tool's `breaker`. It counted as a success before, so a breaker can now open where it did not.
- A tool whose type cannot hold a `Secret` is recorded as before.

## What to do

If your program declares such a tool, its earlier traces may hold a secret:

1. Look in `target/trace`, in the folder your `traces:` block names, and wherever you copied traces to.
2. Delete those traces.
3. Change the secret.

To use a secret in a program, read it with `secret(name)` from `std:secrets`, or take it as a parameter.

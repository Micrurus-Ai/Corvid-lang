# 2026-12-16: a native refusal names the match arm, and a record by its name

When `corvid build` cannot compile a `match`, it now says which arm and why:

```
program has a `match` on `Result<View, String>` whose `Err(...)` arm calls a
function passed as a value in its body, which native code does not run in a
`match` arm yet; it runs on the interpreter (`corvid run --target interp`)
```

Before, it said "this match pattern or arm requires the interpreter".

A refused method names your record too: "`reverse` on `List<Note>`", where it said `List<struct>`.

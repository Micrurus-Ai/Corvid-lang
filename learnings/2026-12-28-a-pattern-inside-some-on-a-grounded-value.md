# 2026-12-28: a literal inside `Some(...)` on a grounded value, with `corvid build`

```corvid
kept = Some(summarize())          # Option<Grounded<String>>
return match kept:
    Some("short") -> "the short one"
    Some(other) -> "another"
    None -> "none"
```

A built program now matches a literal inside `Some(...)` when the value is grounded, as `corvid run` does: a text or a number held in a plain `Option`, and a grounded `Option` a prompt or a record gave you (`Some("short")`, `Some(3)`, `Some(None)`).

Before, `corvid check --native` passed the first kind and `corvid build` then refused it with "this pattern requires the interpreter".

Still not built: a name inside another pattern within `Some(...)` on a grounded `Option`, such as `Some(Some(title))`. `corvid build` refuses it, names the arm and tells you to bind the payload with `Some(name)` and match on that.

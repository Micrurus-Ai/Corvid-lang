# Text never reads as NaN or an infinity

`text.parse_float()` no longer reads NaN, an infinity, or zero from a number that is not zero:

```corvid
"2.5".parse_float()      # Ok(2.5)
"+5".parse_float()       # Ok(5.0)
"nan".parse_float()      # Err("not a number: `nan`")
"-Infinity".parse_float() # Err("not a number: `-Infinity`")
"1e400".parse_float()    # Err("too large for a Float: `1e400`. Write a number between ...")
"1e-500".parse_float()   # Err("too near zero for a Float: `1e-500`. Write 0, or a number no nearer to zero than 5e-324.")
```

It reads exactly as a query, a form, a path and a flag of `corvid act` read a `Float`, on both engines. A person's answer to `ask` for a `Float` is read the same way.

A `Float` sent `+5` in a query, a form, a path or a flag is now taken as `5.0`. In a form or a query the sign is written `%2B`, as a browser writes it, because a bare `+` there is a space.

To read a word your data uses for "no limit", check for it first:

```corvid
calc read_limit(text: String) -> Result<Option<Float>, String>:
    if text.trim().to_lower() == "inf":
        return Ok(None)
    return Ok(Some(text.parse_float()?))
```

Arithmetic can still make NaN or an infinity (`0.0 / 0.0`, `1.0 / 0.0`); that is a separate decision, not made yet.

Why: [the proposal](../docs/proposals/text-never-reads-as-nan-or-infinity.md).

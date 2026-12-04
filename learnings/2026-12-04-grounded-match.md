# 2026-12-04: match on a grounded value

A `match` now takes a grounded value apart, and what it binds stays grounded:

```corvid
count = match row.text.parse_int():
    Ok(n) -> n            # a Grounded<Int>, still naming its row
    Err(reason) -> row.pages
```

- `Ok(n)`, `Some(x)` and a record pattern such as `Doc { title, .. }` look through `Grounded`, and each bound name carries the value's sources.
- A name, `_` or `x @ ...` binds the whole grounded value as it is.
- Every case must still be covered.
- `match row.text.contains(word): true -> ...` now takes the right arm. Before, it compiled but a literal never matched a grounded value at run time.

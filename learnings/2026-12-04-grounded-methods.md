# 2026-12-04: call a method on a grounded value

A built-in method on a grounded value now works, and its result keeps the sources:

```corvid
for row in Chunk.where(fn (c) -> c.source == "atlas"):
    if row.text.contains("river"):
        titles.append(row.text.to_upper())    # still names its row
```

- `row.text.to_upper()` is a `Grounded<String>`, `row.text.length()` a `Grounded<Int>`, and `row.text.contains(word)` a `Grounded<Bool>` you can use in an `if`.
- A grounded argument grounds the result too: `text.replace(old, grounded_new)`.
- In ordinary code the result is used as a plain value. In an agent marked `@grounded_pure`, keep it grounded or call `.unwrap_discarding_sources()`.

Before, the call was refused as an unknown method, and the only way through dropped the sources.

# 2026-12-06: grounded values in a `match` arm with `corvid build`

```corvid
total = match kind:
    0 -> row.size + 1
    _ -> row.size * 2
```

where `row.size` is a `Grounded<Int>`. This now builds with `corvid build`. Before, the build asked you to bind `row.size` to a name first; `corvid run` never did.

The same holds for a method chain on a grounded value in an arm (`row.label.trim().length()`). The result keeps its sources on both tiers.

Not yet with `corvid build`: the same inside a lambda body.

# 2026-12-06: `match` on a `Decimal`

```corvid
agent tier(price: Decimal) -> String:
    return match price:
        0.00 -> "free"
        2.5 -> "small"
        _ -> "other"
```

This now works, with `corvid run` and `corvid build`. Before, the checker refused it: a number in a pattern was read as a `Float` and did not match a `Decimal`.

An arm matches by value, not by how the literal was written: `2.5` matches `2.50`. A literal inside `Some(...)` works the same way.

Not possible yet, on either tier: a duration literal as a pattern (`90 seconds -> ...`). Compare a duration with `==` in an `if` instead.

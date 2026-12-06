# 2026-12-05: `match` on a `Float` with `corvid build`

A `match` on a `Float` now builds with `corvid build`:

```corvid
agent grade(score: Float) -> String:
    return match score:
        0.0 -> "none"
        0.5 -> "half"
        _ -> "other"
```

Before, it ran with `corvid run` only.

- An arm compares as `==` does: `0.0` matches `-0.0`, and no arm matches NaN, so keep a `_` arm.
- A `Grounded<Float>` works too, and a name an arm binds keeps its sources.
- Not yet with `corvid build`: `Decimal` and duration literal arms.

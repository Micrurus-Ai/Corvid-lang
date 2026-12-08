# 2026-12-06: `match` on a duration

```corvid
agent retry_policy(wait: Duration) -> String:
    return match wait:
        30 seconds -> "quick"
        5 minutes -> "patient"
        _ -> "custom"
```

This now works, with `corvid run` and `corvid build`. Before, a duration literal in a pattern was a parse error, though the grammar reference listed it.

An arm matches by value: `90 seconds` matches a minute and a half, however either was written. A duration literal works inside other patterns too (`Some(1.5 hours)`).

The literal follows the rules it has everywhere else: a calendar unit (`2 days`) is a compile error, with the same reason.

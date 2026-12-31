# Every guard that passes a failure on runs natively

A `match` may have any number of arms whose guard passes a failure on with `?`, and `corvid build` builds it:

```corvid
r = match found:
    Some(t) if parsed(t)? > 10 -> "long"
    Some(t) if parsed(t)? > 2 -> "short"
    Some(t) -> "tiny"
    None -> "none"
```

Before, a built program took at most four, and `corvid build` refused a `match` with more. The arms are tried in order as before, and a guard's failure leaves the agent before any later arm is tried.

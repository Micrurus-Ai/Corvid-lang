# `corvid build` takes a match on a failure's kind and a chunk's JSON

```corvid
agent kind_name(failure: Failure) -> String:
    return match failure.kind:
        Timeout -> "try again later"
        _ -> "failed"

agent main() -> String:
    return try lookup(name).to_string() else failure -> kind_name(failure)
```

- `corvid build` now builds a program that matches on a caught failure's `kind`, and one that calls `to_json()` on a piece `text.chunks(size)` gave. The built program could already run both, but `corvid build` refused them.
- Every program Corvid's own engine-comparison tests run now goes through the same check as `corvid build`. So a feature can no longer pass those tests while `corvid build` refuses it.

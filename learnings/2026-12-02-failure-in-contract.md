# 2026-12-02: A route can answer with the failure it caught

A `Failure` can now be sent as JSON:

```corvid
public agent search(term: String) -> Option<Failure>:
    return try looked_up(term) else failure -> Some(failure)
```

- It crosses as `{"call", "kind", "message"}`, with `kind` written like any variant: `{"tag": "variant", "type": "FailureKind", "variant": "Timeout", "fields": []}`.
- The application contract lists `Failure` and `FailureKind`, so the TypeScript client and the Kotlin, Swift and Python SDKs have both types, and a client can show a notice for each kind.
- A `Failure` is never read from JSON: `Failure.from_json` is refused, because only a caught outage makes one.

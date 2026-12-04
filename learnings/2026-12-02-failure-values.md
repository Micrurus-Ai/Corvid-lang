# 2026-12-02: A `try` fallback can tell which failure happened

`else failure -> …` gives the fallback the failure it answers:

```corvid
agent search(term: String) -> Results:
    return try Results(find_titles(term), "") timeout 2000 else failure -> Results([], notice_for(failure))

agent notice_for(failure: Failure) -> String:
    return match failure.kind:
        Timeout -> "Search is taking too long. Try again in a moment."
        Unusable -> "Search returned something we could not read."
        _ -> "Search is unavailable right now."
```

- `failure.kind` is `Tool`, `Model`, `Database`, `Timeout` or `Unusable`. A `match` must cover every kind or end with `_`.
- `failure.call` is the tool, connector, prompt or model call that failed; for a timeout, the call it was waiting on.
- `failure.message` is the runtime's message, with every secret replaced by `<redacted>`.
- A replay reads the same failure the recorded run did.
- If the program already has a variant named `Timeout` (or another kind's name), that name still means its own variant.
- For now, a program whose fallback reads the failure runs on the interpreter, and a `Failure` cannot be sent as JSON. Send `failure.message`, or a value built from `failure.kind`, instead.
- A tool that repeats a secret it was given in its error no longer passes that secret to the program: the error arrives with the secret replaced.

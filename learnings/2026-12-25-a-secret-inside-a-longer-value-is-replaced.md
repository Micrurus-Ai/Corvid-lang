# A secret inside a longer value is replaced

A trace replaces the value of an environment variable whose name ends in `_KEY`, `_TOKEN`, `_SECRET` or `_PASSWORD` wherever it appears inside any string: a tool's argument, a tool's or a prompt's result, JSON written into a string, a map key, or any other event.

```corvid
tool fetch(auth: String) -> String

agent main(token: String) -> String:
    return fetch("Bearer " + token)
```

Run with `EXAMPLE_API_KEY=fake-secret-value-123` set and `main("fake-secret-value-123")` called, the tool receives `Bearer fake-secret-value-123`, and the trace records the call as `"Bearer <redacted>"`. Before, only a string that was the whole value was replaced.

The trace still replays. Replay compares the live call with its record after replacing the same values, so the call above matches its record. A tool result that held the value is served on replay as recorded, with `<redacted>` in it, because the trace never holds the value.

A value shorter than 6 characters is not treated as a secret. `FEATURE_KEY=1` does not turn every `1` in a trace into `<redacted>`: a value that short can be guessed in moments, so hiding it protects nothing. A `Secret` value is always replaced, whatever its length.

This holds for every trace, on the interpreter and in a built program, because both write their traces through the same code.

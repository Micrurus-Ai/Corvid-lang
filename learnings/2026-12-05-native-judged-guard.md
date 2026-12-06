# 2026-12-05: `with judged` with `corvid build`

A prompt with a judge's guard now builds with `corvid build`:

```corvid
prompt summarise(text: String) -> Summary:
    with repair 1
    with judged "contains no names" min 0.9
    """Summarise {text}"""
```

The judge scores every answer. A score below the floor is retried under `with repair`, with the verdict as feedback, and fails the call when no attempt passes, the same as with `corvid run`. Each judge call is traced and charged.

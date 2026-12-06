# 2026-12-05: `rollout` with `corvid build`

A prompt that tries a new model on a share of its calls now builds with `corvid build`:

```corvid
prompt answer(question: String) -> String:
    rollout 10% candidate, else current
    """Answer {question}"""
```

Each call's choice is in the trace (`ab_variant_chosen`), the chosen model's own sampling is sent, and `CORVID_ROLLOUT_SEED` fixes the sequence of choices, the same as with `corvid run`.

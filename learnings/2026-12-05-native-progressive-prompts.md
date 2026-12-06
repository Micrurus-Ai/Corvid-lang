# 2026-12-05: `progressive:` with `corvid build`

A prompt that tries a cheap model first now builds with `corvid build`:

```corvid
prompt answer(question: String) -> String:
    progressive:
        cheap below 0.9
        mid below 0.5
        deep
    """Answer {question}"""
```

Each stage's model is asked in turn, and the first answer whose confidence reaches its stage's threshold is kept. Each selection and each escalation is in the trace, the same as with `corvid run`.

Not yet with `corvid build`: a progressive prompt that takes a grounded argument. It runs with `corvid run`.

For tests: with `CORVID_TEST_MOCK_LLM=1`, `CORVID_TEST_MOCK_LLM_CONFIDENCE='{"answer": 0.6}'` makes the stand-in model report that confidence for every answer to `answer`.

# 2026-12-06: `escalate_to` with `corvid build`

A streamed prompt's escalation now builds with `corvid build`:

```corvid
prompt explain(topic: String) -> Stream<String>:
    with min_confidence 0.7
    with escalate_to careful
    """Explain {topic}"""
```

When the first answer's confidence is below 0.7, `careful` is asked to continue from it, and the loop reads `careful`'s answer. The trace records the upgrade (`StreamUpgrade`), the same as with `corvid run`.

A prompt with `escalate_to` is answered whole and read as one item, on both tiers.

Not yet with `corvid build`, refused by name: `escalate_to` together with `system:`/`user:` messages, a history parameter, `cacheable`, a `judged` guard, `calibrated` or `with batch`.

For tests: `CORVID_TEST_MOCK_LLM_CONFIDENCE` takes `prompt@model` keys, so a stronger model can answer more surely than the first (`{"explain@careful": 0.9}`).

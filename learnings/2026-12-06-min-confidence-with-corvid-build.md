# 2026-12-06: `min_confidence` with `corvid build`

A streamed prompt's confidence floor now builds with `corvid build`:

```corvid
prompt explain(topic: String) -> Stream<String>:
    with min_confidence 0.6
    """Explain {topic}"""
```

The stream stops at the first piece whose confidence is below the floor, the same piece as with `corvid run`. A piece the model gives no confidence for has the prompt's declared confidence.

Still not with `corvid build`: `escalate_to`.

For tests: `CORVID_TEST_MOCK_LLM_STREAM_CONFIDENCE` gives the stand-in model the confidence each piece of a prompt's streamed answer reports (`{"explain": [0.9, 0.9, 0.3]}`).

# 2026-12-05: `with provider_cache` with `corvid build`

A prompt that asks its provider to cache its fixed text now builds with `corvid build`:

```corvid
prompt brief(notes: String) -> String:
    with provider_cache
    "Follow the house style. Summarize: {notes}"
```

The text before the first placeholder is marked for the provider's cache, the same point `corvid run` marks, and a cache write is charged at the model's declared cache write price.

Not yet with `corvid build`: a cached prompt that uses `system:` messages. It runs with `corvid run`.

For tests: with `CORVID_TEST_MOCK_LLM=1`, setting `CORVID_TEST_MOCK_LLM_REQUESTS` to a file path makes the stand-in model write each request it receives there, one JSON line each.

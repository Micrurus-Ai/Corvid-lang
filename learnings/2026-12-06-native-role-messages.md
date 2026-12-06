# 2026-12-06: `system:` and `user:` messages with `corvid build`

A prompt written as role messages now builds with `corvid build`:

```corvid
prompt brief(notes: String, tone: String) -> String:
    with provider_cache
    system: "Follow the house style. Be {tone}."
    user: "Summarize: {notes}"
```

Each message is sent with its role, and `with provider_cache` asks the provider to cache the system text, the same as with `corvid run`.

Not yet with `corvid build`: a prompt that takes a history parameter (`history: List<AiMessage>`). It runs with `corvid run`.

For tests: the stand-in model's request log (`CORVID_TEST_MOCK_LLM_REQUESTS`) now includes each request's `messages`.

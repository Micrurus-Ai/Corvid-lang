# 2026-12-07: connecting a live model takes a key and a model

To ask a real model, set the provider's key **and** name one of its models:

```sh
export ANTHROPIC_API_KEY=your-key
export CORVID_MODEL=claude-haiku-5-5
corvid run --live --record
```

A key alone is not enough. Corvid never picks which model you pay for, so with no model named the run stops and says what to set:

```text
no model is named, so there is none to ask. Set CORVID_MODEL to a model of the provider whose key you set (ANTHROPIC_API_KEY, OPENAI_API_KEY or GEMINI_API_KEY), add `default_model = "..."` to corvid.toml, or pass `model=` per call. A key alone does not choose a model: which model answers, and at what price, is yours to say.
```

To keep the choice with the project instead of your shell, put `default_model = "..."` in `corvid.toml`.

# A built server says where its model answers come from

A server built with `corvid build --target=server` now says at start, in `corvid serve`'s words, where a program's model answers come from:

```text
  model calls go to claude-opus-5-5, but ANTHROPIC_API_KEY is not set: they fail until it is
  no model is set: a prompt that names no model of its own fails when it is called (set CORVID_MODEL and the provider's key)
  model calls answered from recorded answers (/srv/notes/answers)
```

It reads the model from `CORVID_MODEL` and recorded answers from `CORVID_RECORDED_ANSWERS_DIR`, as the program's prompts do when they run. A program with no prompt prints none of these lines.

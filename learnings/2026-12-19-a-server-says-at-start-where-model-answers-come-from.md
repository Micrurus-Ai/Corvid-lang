# A server says at start where its model answers come from

When `corvid serve` starts a program that asks a model, one of its first lines says where the answers will come from:

```text
  model calls answered from recorded answers (answers)
  model calls go to claude-opus-5-5
  model calls go to claude-opus-5-5, but ANTHROPIC_API_KEY is not set: they fail until it is
  no model is set: a prompt that names no model of its own fails when it is called (set CORVID_MODEL and the provider's key)
```

A program with no prompt prints none of them. A built server does not print the line yet.

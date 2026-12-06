# 2026-12-05: `requires:` and `output_format:` with `corvid build`

A prompt that states what its model must be able to do now builds with `corvid build`:

```corvid
prompt hard(question: String) -> String:
    requires: expert
    """Answer {question}"""
```

The cheapest declared model that qualifies answers, the selection is in the trace (`model_selected`), and that model's own sampling is sent, the same as with `corvid run`.

- A declared model is a candidate only when it names a `provider:`.
- `output_format:` goes before a `route:` block, and a model the route names must produce that format.

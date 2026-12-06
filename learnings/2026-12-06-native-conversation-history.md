# 2026-12-06: conversation history with `corvid build`

A prompt that takes the conversation so far now builds with `corvid build`:

```corvid
prompt chat(history: List<AiMessage>, question: String) -> String:
    route:
        _ -> assistant_model
    with max_tokens 400
    system: "Be terse."
    user: "{question}"
```

The system message, the history in order and the new turn are sent as role messages. When the model declares a `context_window`, the oldest history is dropped until the conversation fits, leaving room for the answer (`max_tokens`); a conversation that cannot fit even with no history fails the call. This is the same with `corvid run`.

- `route:` goes before `with max_tokens`.
- A history entry's role must be `system`, `user` or `assistant`.
- With this, every prompt clause builds with `corvid build` except a streamed prompt's `min_confidence` and `escalate_to`.

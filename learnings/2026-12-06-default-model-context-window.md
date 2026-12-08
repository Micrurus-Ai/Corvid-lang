# 2026-12-06: the default model's `context_window` now applies

```corvid
model small:
    context_window: 8000

prompt chat(history: List<AiMessage>, question: String) -> String:
    system: "Be brief."
    user: "{question}"
```

Run with `small` as the default model (`CORVID_MODEL=small`), `chat` now drops its oldest history to fit 8000 tokens, as a prompt with `route: _ -> small` always did. Before, a prompt that named no model was sent its whole history whatever the default model declared.

This holds with `corvid run` and `corvid build`, for prompts that answer whole and for streamed prompts.

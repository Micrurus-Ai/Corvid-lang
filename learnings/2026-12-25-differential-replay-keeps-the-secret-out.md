# Differential replay keeps the secret out

Replaying a trace against another model (`corvid replay --model`, a model swap in `corvid test --from-traces`, the shadow daemon, or a built program run with `CORVID_REPLAY_MODEL`) compares each live answer with the recorded one. The trace shows an environment secret as `<redacted>`, so the live answer is now compared in that same form.

```corvid
prompt describe_access(service: String) -> String:
    """Describe the access to {service}."""

agent access_bot() -> String:
    return describe_access("billing")
```

Recorded with `EXAMPLE_API_KEY=abc123` set and the model answering `use token abc123`, the trace holds `use token <redacted>`. A replay where the other model gives the same answer now reports no divergence; before, it was reported as diverging. A replay where it answers `revoke token abc123` reports the live answer as `revoke token <redacted>`: the secret is in no divergence, printed or written. The program itself still receives the live answer as the model gave it.

The same holds for a local model's outputs (a tensor model, a tokenizer, embeddings, a reranker, speech, transcription and generated media).

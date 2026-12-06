# 2026-12-05: `cacheable` prompts with `corvid build`

A prompt declared `cacheable: true` now builds with `corvid build`:

```corvid
prompt classify(ticket: String) -> String:
    cacheable: true
    """Classify {ticket}."""
```

A repeated call with the same arguments is answered from the cache without asking the model, and the trace shows each lookup (`prompt_cache`, hit or miss), the same as with `corvid run`.

Still `corvid run` only, each refused by name by `corvid build`: `with provider_cache`, a conversation, a judge's guard, `calibrated`, `rollout`, `progressive`, `ensemble`, `adversarial`, a required capability, `min_confidence` and `escalate_to`. They are planned in order in the proposal "the remaining prompt clauses in native code".

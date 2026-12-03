# 2026-12-04: native builds honour sampling settings

A prompt with `with temperature`, `with top_p` or `with max_tokens` now runs in native code, sending those settings to the model. So does a prompt routed to a `model` declaration that sets them; before, a native build ignored the model's settings. Both tiers resolve them the same way: the prompt's own settings first, then the model's.

### Native prompts send their sampling settings

Since #202, native code refuses every prompt clause it does not honour, and sampling was the most common one: a prompt with `with temperature 0.2` ran only on the interpreter. Native code also ignored the sampling a `model` declaration sets, and the refusal never looked there: a prompt routed to `model fast: temperature: 0.3` ran natively at the adapter's default temperature.

**Now:** `IrPrompt::sampling(model)` in `corvid-ir` resolves a call's sampling: the prompt's own `with temperature/top_p/max_tokens`, then the routed model's declared fields, then the adapter's default. The interpreter's `resolve_sampling` calls it, and so does native lowering, which passes the result to `corvid_prompt_call_typed` as three plain values (`NaN`, or a negative token count, for the default). The runtime puts them on the request, so the trace's `LlmCall` records them on both tiers.

**Proof:** `sampling_reaches_the_model_on_both_tiers` routes a prompt with `with max_tokens 50` to a model declaring `temperature: 0.3`; both tiers record `{"temperature": 0.3, "max_tokens": 50}`. The `native_ability` test now runs a sampled prompt natively and refuses `with provider_cache` by name. Native prompt parity (10), native prompt JSON (4), the IR (43) and interpreter (300) unit tests pass.

### Native prompts record which route arm chose their model

A routed prompt, `route: _ -> fast`, records a `ModelSelected` event on the interpreter: the model, the route arm that chose it, its version, capability and output format, and the call's cost estimate. A native build recorded nothing, so its trace showed the model on the `LlmCall` but not why it was chosen or what it was expected to cost. The trace is where a person sees what an agent did, so the two tiers should not differ there.

**Now:** `Runtime::select_named_model_recorded` describes the named model, holds it to the prompt's required output format and records the event. The interpreter's route and stage selection calls it, and so does native code. Native code passes the route arm that chose the model to `corvid_prompt_call_typed`, with the prompt's own `max_tokens` for the estimate.

**Found on the way (own commit):** there were two token estimators. The interpreter took a quarter of a prompt's characters; the runtime's fallback selection took a quarter of its bytes, rounded up. They disagreed on text that is not ASCII or whose length is not a multiple of four. `corvid_runtime::estimate_tokens` and `DEFAULT_COMPLETION_TOKEN_ESTIMATE` are now the one rule, and the interpreter uses them.

**Proof:** `sampling_reaches_the_model_on_both_tiers` now also compares the `ModelSelected` events: both record `answer`, `fast`, arm 0 and the same cost estimate. Native parity (306), the three native replay suites, native prompt JSON (4), the interpreter (300) and runtime (644) unit tests pass.

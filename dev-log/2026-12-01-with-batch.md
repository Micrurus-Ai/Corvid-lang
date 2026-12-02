# 2026-12-01: `with batch`, the language and the runtime's steps (batch requests BR-3a)

**What shipped.**
- **The language:** `with batch` on a prompt is parsed, lowered onto the IR prompt, and checked. A prompt a batch cannot answer is `E0260`: one that streams, calls functions, makes several model calls per call (`progressive`, `ensemble`, `adversarial`), or is routed to a local model.
- **Prices:** a model can declare `batch_input_cost_per_million` and `batch_output_cost_per_million`, both or neither and only beside the ordinary prices, in source or in `corvid.toml`. `CallPrices::for_batch` charges them, and the budget and the usage ledger price a batch call through the same `model_call_cost_for`.
- **The runtime:** `Runtime::call_llm_batch` refuses a call outside a durable job, naming `corvid jobs enqueue`, and refuses a provider with no batch API. Neither is ever sent as an ordinary call. Inside a job, `runtime/batch_calls.rs` takes one step per run under the call's journal label: it records the intent, submits under a custom id, records the batch id and waits; or it checks the batch and waits again, returns the answer, or fails with the provider's reason. A run that finds an intent without a batch id looks the batch up by its custom id before submitting.
- **Providers:** an adapter offers its batch API through `LlmAdapter::batch`, the `BatchApi` trait in `llm/batch.rs` (submit, find, check). A declared model forwards it to its provider with the provider's id. No real provider implements it yet; OpenAI and Anthropic are BR-3b and BR-3c.
- **The VM:** a batch prompt calls `call_llm_batch`. Its `with repair` retry is a batch too, never an ordinary call at the ordinary price.
- **Native and wasm:** both refuse a batch prompt by name.

**Decisions.**
- One step per run, each recorded before the next is taken. A run can stop at any point and the next one knows where it was.
- No fallback model for a batch call. A fallback would be an ordinary call at the ordinary price, which the author did not choose.
- Check after 1, 2 and 4 minutes, then every 10. These are when to look again, which costs nothing, so they are not a declared policy.
- Simpler forms considered: `batch: true` as a prompt field, and a `batch` keyword before `prompt`. `with batch` won because it sits with the other per-call modifiers (`with provider_cache`, `with repair`), reads as a plain description, and was agreed with frontend in review item 14.

**Across the tiers.** The backend gets the price in one word. A page and an assistant get the job's receipt and status in BR-4, and the job's host events (`llm.batch_submitted`, `llm.batch_waiting`, `llm.batch_answered`) already carry the batch id and the provider's progress for them.

**Found and filed.** Native and wasm batch prompts. A batch prompt that calls functions. The contract's cost bound for a batch prompt, which still uses the ordinary prices.

**Tests.** `crates/corvid-driver/tests/batch_prompts.rs`, through the real job executor:
- the job waits twice without using an attempt, then finishes;
- it is submitted once, and its earlier tool call is not repeated;
- it is charged at the batch price;
- a job that lost its batch id finds the batch by custom id and does not submit again;
- the call is refused outside a job and for a provider with no batch API;
- `E0260` for a streaming prompt;
- the batch prices come as a pair.

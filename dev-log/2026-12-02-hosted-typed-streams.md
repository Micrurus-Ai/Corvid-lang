### Hosted models stream typed items (TS-3)

A `Stream<Issue>` prompt on OpenAI, Anthropic, Gemini or Ollama now yields each issue as soon as the provider finishes writing it. Before, a structured answer was always read whole.

**Now:**
- **One item relay.** `llm::item_relay` reads a provider's streamed text with the same reader the interpreter uses. It turns each item back from the provider's own form, as the whole-answer path does: OpenAI's strict mode asks for a tuple as an object of `item_0`, `item_1`, ... Then it passes on `{"items": [...]}`. Traces, replays and the interpreter see exactly the items a whole answer gives.
- **Each provider:**
  - OpenAI and compatible servers stream the JSON content.
  - Anthropic streams the tool input (`input_json_delta`).
  - Gemini and Ollama stream the JSON text.
  Any other structured answer is still read whole.

**Found and fixed:**
- **Gemini and Ollama:** their streams built their own request body without the sampling settings, so a streamed answer ignored `with max_tokens` and temperature. Each now sends the request a whole call sends, built by one function.
- **Missing endings and usage:**
  - Gemini's stream never ended with `done`;
  - Gemini's, Ollama's and Anthropic's streams reported no usage, so a streamed call was recorded with zero tokens.
  Every stream now carries its usage on the last chunk. An Anthropic stream that ends before `message_stop` is a failure, not a silent end.

**Proof:**
- `crates/corvid-driver/tests/hosted_typed_streams.rs`: each provider's own stream format, split inside items, yields the two items in order, and the request asks to stream `{"items": [...]}`;
- `item_relay` unit tests: OpenAI's tuple form turned back at every split point, an empty list, and unfinished or misshapen answers refused;
- the runtime's 617 tests and the provider tests pass.

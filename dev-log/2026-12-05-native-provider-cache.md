### `with provider_cache` in native code

**The gap.** `with provider_cache` asks a provider whose prompt cache is opt-in to keep the prompt's fixed text, which is most of the saving on a long instruction block. Native code refused it by name. The plan set it aside as blocked: nothing showed what a built binary sends.

**What was built** ([the remaining prompt clauses](../docs/proposals/native-prompt-clauses.md), NC-2).
- **One rule for the point.** Where the fixed text ends was computed in the interpreter. It is a fact of the declaration, so it is now `IrPrompt::provider_cache_point`, read by the interpreter and by the native lowering.
- **The request carries it.** The prompt export takes the number of bytes of fixed text and puts the point in every attempt's request, as the interpreter does. The runtime's cache write price check then applies to a native call exactly as to an interpreted one.
- **A way to see a binary's requests.** The test stand-in model (`CORVID_TEST_MOCK_LLM=1`) writes each request it is sent to the file `CORVID_TEST_MOCK_LLM_REQUESTS` names: the prompt, the model, the text and the cache point. It is a test tool, in the adapter only tests use, and it will show the role messages a conversation sends when that slice is built.

**Narrowed, and said so.** A cached prompt with `system:` messages marks the end of its system text. It is a conversation, which native code still refuses by name; NC-10.

**Three tiers.** AI: a compiled service pays the cached price for its instructions as the tested program does. Backend: one rule decides the point for both tiers, so they cannot drift. UI: nothing new.

**Proof.** One program with a cached prompt and a plain one runs on both tiers. Both send the same text; the cached prompt marks the end of its fixed text at the same byte, and the plain prompt marks nothing. The binary releases every allocation.

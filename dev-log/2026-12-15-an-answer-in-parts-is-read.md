### An answer written in parts is read

**Why.** The owner asked for the starter board to be tried with Mistral as well as Claude and OpenAI. Mistral's small model answered. Its large model failed every call before Corvid was involved in the comparison, and the cause is in what Corvid would do with the same answer: `mistral-large-latest` reasons before it answers and writes `content` as a list of parts, `[{"type": "thinking", ...}, {"type": "text", "text": "..."}]`. Corvid read `content` only as a string, so such a call fails with "response missing `choices[0].message.content`".

**What this change does.**
- `message_text` in `crates/corvid-runtime/src/llm/openai.rs` reads a message's content written either way. For a list, the answer is its `text` parts joined; reasoning parts are not the answer and are left out.
- It is used for a whole answer and for each piece of a streamed one.
- The server-that-speaks-OpenAI's-API adapter had its own copy of the reading. It now calls OpenAI's (`extract_response_as`), so there is one.

**Decisions.**
- Reasoning is dropped, not shown. A prompt's result is its typed answer; reasoning text in a `String` result would be a wrong result. Keeping a model's reasoning where a developer can read it (the trace) is worth having and is not built here.
- A part that says it is text and has none is refused, as content that is neither a string nor a list is: the error names the field. A list with no text parts is an empty answer, which the caller's decoding then refuses for a typed result.

**Found while doing this.** The second copy of the reading in `openai_compat.rs` (its comment said it was inlined on purpose) is exactly the duplicate the single-source rule warns about: Mistral is reached through that adapter, so fixing only OpenAI's reading would have fixed nothing for Mistral.

**Using all three tiers.** A model-layer fix: any prompt, on a page, in a route or called by an assistant, now works with a model that reasons first, through the same declaration.

**Also here.** `scripts/try_board_with_a_live_model.py` refused to start unless a Claude, OpenAI or Gemini key was set. It now also takes the key of a server that speaks OpenAI's API, so the board can be tried with one.

**Tested.** Unit tests: an answer in parts read as a typed answer and as text, through both adapters' reading; content that is neither refused by name. Live, the starter board through `corvid serve` with `openai-compat:https://api.mistral.ai/v1:mistral-large-latest`: 10 of 10 messages held, where before the fix every call failed. With `mistral-small-latest`, which answers with a plain string: 7 of 10 (it plans where it should move, twice, and once says nothing needs changing).

**Not tested.** A streamed answer in parts against a live server; the shape of a streamed reasoning part is taken from the whole-answer shape.

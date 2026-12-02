### A typed stream yields each item as it closes (TS-2b)

TS-2a made `Stream<Issue>` yield every item the model lists, all at once when the answer ended. Now each item is yielded as soon as its text closes, while the model is still writing the rest, when the model streams. Local models now stream their tokens.

**Now:**
- **Local models stream.** `GgufFile::generate_streaming` hands on the answer's text as each token is chosen. A character whose bytes are split across tokens is held until it is whole. The local adapter's `stream` sends that text, so `Stream<String>` prompts stream from local models too, where before they answered whole.
- **Items as they close.** The interpreter reads the streamed text through the TS-1 reader. It decodes each item as soon as it closes and checks it against its type, checking `max_tokens` as the text arrives. The latest item is held until the next one arrives, so the last item carries the call's cost. A failure after some items still delivers every whole item first, then ends the stream with the reason.
- **Only when nothing needs the whole answer.** Some prompts can only be checked whole, because an item already delivered cannot be taken back: a dispatch clause, `with repair`, a strict citation, a judge, calibration, or anything grounded. Those keep the TS-2a path and yield their items when the answer ends, so none of those guarantees is weakened.

**Found and fixed:**
- **Reader:** the TS-1 reader read an object with no `items` list as zero items, so an answer of the wrong shape passed as an empty stream. It now refuses it.
- **Key:** the reader's key is the runtime's `ITEMS_KEY`, held equal to `corvid_prompt_format::STREAM_ITEMS_KEY` by a test, because the runtime does not depend on the type crates.

**Proof:**
- **Interpreter:**
  - items arrive before a dropped connection ends the stream;
  - a malformed second item fails, naming it;
  - an unfinished list fails;
  - a `with repair` stream is answered whole, not streamed;
  - the key test.
- **Local GGUF:** the streamed answer's trace has more than one chunk boundary, its items match the whole constrained answer, and a replay reads no weights.
- **Reader:** an object without `items` is refused.
- **Generation:** text pieces join to the answer, with a split character handed on whole.

# Streamed prompts in native code

**Status:** planned 2026-12-06; NS-1 to NS-4 built the same day. No grammar change: `Stream<T>` prompts, `for` over a stream, `min_confidence` and `escalate_to` are already parsed, checked and run by the interpreter. This makes native code run them the same way instead of refusing them.
**Owner:** backend (Claude Code, Windows session).
**Roadmap:** the last part of "Native prompts honour only part of a prompt's clauses" in [backend-ai-roadmap](../backend-ai-roadmap.md). [The remaining prompt clauses](native-prompt-clauses.md) built every other clause and left `min_confidence` and `escalate_to` here, because both act on a streamed answer.

## The problem

```corvid
prompt explain(topic: String) -> Stream<String>:
    with min_confidence 0.6
    """Explain {topic}"""

agent main() -> String:
    answer = ""
    for piece in explain("tides"):
        answer = answer + piece
    return answer
```

A chat application streams. A program built with `corvid build` refuses any `Stream<T>` today (`StreamLoweringNotImplemented`): there is no native stream value, no way to loop over one, and so no way to run the two prompt clauses that act on one. Every such program runs on the interpreter only.

## What exists

- **The runtime already streams.** `Runtime::call_llm_stream` checks prices and budgets, records `LlmCall` when the stream opens and `LlmResult` with the chunk boundaries when it ends, replays a recorded stream at its recorded boundaries, and returns an owned stream of `{delta, done, usage, confidence}`. Every provider adapter implements it. `StreamItemReader`, which reads typed items out of a streamed `{"items": [...]}` answer, is in the runtime too.
- **The interpreter adds, per chunk:** cumulative tokens against `max_tokens`, the chunk's confidence against `min_confidence`, and the prompt's declared cost on the last chunk. A failure is delivered as the stream's next item, not raised at the call. This logic lives in the interpreter (`dispatch_streaming_prompt`).
- **Native code has an opaque runtime value already:** a `Tensor` is an 8-byte heap value holding a Rust object the collector does not trace into and drops once. A stream can be the same.
- **A native `for` is index-based:** it snapshots a list and reads items by index. A stream needs a different loop header: ask for the next item, leave when there is none.

## The design

1. **A native stream is an opaque heap value.** Like a tensor: an 8-byte payload holding a boxed Rust `NativeStream`, with its own type information and a drop the allocator calls once. Dropping it drops the provider stream, which cancels the request, as dropping an interpreter stream aborts its producer.
2. **The per-chunk rule moves to the runtime.** A `PromptStream` in `corvid-runtime` wraps `call_llm_stream`'s stream and applies what the interpreter applies today: token counting and `max_tokens`, `min_confidence` against each chunk's confidence (the prompt's declared confidence when the model reports none), and the declared cost on the last chunk. It yields `Result<chunk, error>`. The interpreter's producer task and the native stream both read from it, so the two tiers cannot disagree about when a stream fails.
3. **Opening is the prompt call's request half.** `corvid_prompt_stream_open` takes what `corvid_prompt_call_typed` takes for its request (the rendered text, role messages, model, sampling, cache point) plus `max_tokens`, `min_confidence` and the declared confidence and cost, and returns the stream value. A failure to open is an outage like a failed call.
4. **`for` asks for the next item.** `corvid_stream_next(stream, out) -> i64` answers 1 with a fresh item the loop variable owns, or 0 at the end. A stream error is raised there, at the `next`, where the interpreter raises it inside the loop. The loop releases the stream when it exits, by `break` and `return` included.
5. **Pulled, not pushed.** The native loop waits for each chunk on the runtime's handle; there is no producer task and no buffer between the provider and the loop. So `backpressure` has nothing to bound and a native stream ignores the policy: the consumer is always exactly one item behind. The reference says so.

## Alternatives considered

- **A producer task and a channel, as the interpreter has.** It would give backpressure policies a meaning natively, but it needs a second thread of control feeding a compiled loop, with chunks crossing between them. A pulled stream has neither, and is the simplest thing that makes the common case (read the answer as it arrives) work. A stream that must outlive its loop, below, may need the task; it is left for then.
- **Collect the whole answer and loop over a list.** It needs no stream value at all, and it is not streaming: the first word arrives when the last one does. Refused.
- **Run streamed prompts through an embedded interpreter.** The same refusal as for the prompt clauses: two engines in one binary.

## Across the tiers

- **AI:** the two clauses that act while an answer arrives (`min_confidence` stops a stream that turns unsure; `escalate_to` hands it to a stronger model) work in a compiled service as in the tested program.
- **Backend:** a native route can stream a model's answer. One rule decides when a stream fails, on both tiers, and a recorded stream replays on either.
- **Frontend:** a screen that shows an answer as it arrives gets the same chunks from a compiled server. Serving a stream from a native route is its own slice (NS-5) and needs the frontend session's review of the wire format, which already exists for the interpreter (`chunk`, `completed`, `failed` events).

## Slices

- [x] **NS-1. The per-chunk rule in the runtime** (2026-12-06). Built as a meter, not a wrapped stream: `corvid_runtime::prompt_stream::PromptStreamMeter` takes each chunk a provider sends and answers the chunk as the program receives it, or why the stream stops. It is synchronous and holds no stream, so the interpreter's producer task and a native `next` can both call it. The interpreter's `dispatch_streaming_prompt` uses it. No native change. Tests: three unit tests of the meter, and the interpreter's stream tests unchanged.
- [x] **NS-2. A `Stream<String>` prompt read by a `for` loop** (2026-12-06). As built:
  - **The value.** `corvid_typeinfo_Stream` in the allocator and `ffi_bridge/prompt_stream_object.rs`: an 8-byte payload holding the provider's stream and the NS-1 meter. Dropping it cancels a request whose answer was not read to its end.
  - **Opening.** `corvid_prompt_stream_open` sends what a whole-answer call sends: the rendered text, role messages, a history fitted to the model's context window, sampling and the provider cache point. The conversation is built by one helper both calls use (`ffi_bridge/prompt_conversation.rs`).
  - **The loop.** `corvid_stream_next(stream, item)` answers 1 with a new string the loop variable owns, or 0 at the end. The ownership pass types the loop variable as the stream's item, so it is released like any other owned local.
  - **Failure inside the loop.** A stream can fail at any item. The outage expansion places the test every failing call gets as the loop body's first statement; on a held failure `next` answers 1 with an empty item, the test unwinds by an ordinary `return`, and the ownership pass releases what is live. So a `try` around an agent that reads a stream catches a cut stream exactly, with no special case.
  - **Wider than planned:** a stream held in a local (`saved = explain(x)` then `for piece in saved`) works, because the outage expansion hoists every prompt call into a local anyway. A `parallel:` arm that reads a stream is tested and runs, not refused: `next` waits through the one wait every bridge call uses, which lets the other arms run.
  - **Still refused by name:** a stream an agent returns or yields, a stream in a list or a record, the stream operators, a stream of typed items; and on a streamed prompt, every clause that needs the whole answer (`route`, `progressive`, `rollout`, `ensemble`, `adversarial`) or that the interpreter's live path does not apply (`cacheable`, a `judged` guard, `cites strictly`, `calibrated`, `with batch`), with `min_confidence` (NS-3) and `escalate_to` (NS-5).
  - **Differs from the interpreter, by design:** a native stream is pulled, so a loop that leaves early has asked for nothing more and the request is cancelled; the interpreter's producer may have read further ahead. A model call in the loop's body is therefore recorded before the stream's result natively and often after it on the interpreter; each prompt's own events are in the same order on both.
  - **Tests** (`crates/corvid-driver/tests/native_prompt_streams.rs`, both tiers each): the pieces, the recorded call and answer with chunk boundaries, and replay of the recorded run in the binary; a model call in the loop body; a loop left by `break` and by `return`; a stream cut midway under `try`; the token limit stopping at the same piece; two `parallel:` arms each reading a stream; a history cut to the model's context window. Every native run is checked for leaks under the collector.
- [x] **NS-3. `min_confidence`** (2026-12-06). The call passes the floor and the prompt's declared confidence to `corvid_prompt_stream_open`, and the NS-1 meter holds each piece to it, so both tiers stop at the same piece with the same reason. The clause leaves the refusal list for a `Stream<String>` prompt. A both-tier test reads an answer whose third piece falls below the floor, and one whose pieces all pass.
- [x] **NS-4. Typed items** (2026-12-06). `Stream<Review>` and `Stream<Int>` are read item by item in a built binary.
  - **One rule for both tiers.** How a typed answer is read (tokens against the limit, each item handed over as its text completes) moved from the interpreter into `prompt_stream::PromptItemMeter` as a pure move, then gained two fixes: a typed stream is held to `min_confidence`, which the interpreter ignored on this path, and a malformed item is named by its own place when one chunk completes several.
  - **Native.** The call asks the model for `{"items": [...]}` through the schema rule every tier reads (`prompt_reply_schema`) and passes the item type's decode plan. `next` decodes one item when the loop asks for it, with the decoder a whole-answer call uses. An answer that is not the items asked for is an unusable reply, which a `try` takes.
  - **Refused by name:** a typed stream `with repair` or with a grounded argument (the interpreter answers those whole), and a stream of partial snapshots or of grounded or untrusted items.
  - **Tests** (both tiers): records and whole numbers with the same recorded call and answer; a malformed second item failing after the first was read, with and without `try`; unit tests of the meter.
- [ ] **NS-5. `escalate_to`,** on the whole-answer path the interpreter uses for it, with `StreamUpgrade` written by the runtime for both tiers.
- [ ] **NS-6. Streams that leave the agent:** an agent that returns a stream, `yield`, a served route. Needs the producer-task question above answered.

## Risks, and how each slice meets them

- **Waiting inside a loop body that also calls a model.** A native call waits on the runtime's handle, and the loop's `next` waits on it too. They never wait at once (the loop body runs between two `next`s), but NS-2's test calls a prompt inside the loop to prove it.
- **`parallel:` arms.** An arm that loops over a stream waits on its own stack. Planned as a refusal until tested; NS-2 tested it instead, and it runs.
- **Deadlines.** A `try ... timeout` around the loop must bound each `next`, as it bounds a call. `next` waits within the current deadline, like every bridge call.
- **A stream dropped early.** Natively the request is cancelled at once and no `LlmResult` or usage is recorded. The interpreter records none either unless its producer had already read the answer to its end. Neither tier accounts for what the provider generated before the loop left; that is filed on the roadmap.
- **Replay.** A model call inside the loop body is recorded between the stream's `LlmCall` and its `LlmResult`; the runtime's replay already reads a streamed result ahead. NS-2's test replays the recorded run natively.

## Not in scope

- New stream syntax or operators.
- Changing what `backpressure` means on the interpreter.
- Native speech-to-text streaming, which waits on NS-6.

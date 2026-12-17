# Streamed prompts in native code

**Status:** planned 2026-12-06; NS-1 to NS-4, NS-5a and NS-5b built the same day. No grammar change: `Stream<T>` prompts, `for` over a stream, `min_confidence` and `escalate_to` are already parsed, checked and run by the interpreter. This makes native code run them the same way instead of refusing them.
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
- [ ] **NS-5. A streamed prompt answered whole,** and with it `escalate_to`. Planned 2026-12-06; design in "A streamed prompt answered whole" below. Split:
  - [x] **NS-5a** (2026-12-06). A `Stream<String>` prompt with a `route`, a `rollout` or `progressive` stages is answered by the ordinary native call and read as a stream of one item. The call writes the answer's confidence and tokens beside it, and `corvid_stream_of_answer` holds the answer to `max_tokens` and `min_confidence` before the loop reads it. Tests, both tiers: a routed and a staged prompt read as one item with the same recorded calls; an answer over its token limit, and one below its floor, failing the stream at its first item with the same reason.
  - [x] **NS-5b** (2026-12-06). `escalate_to`. The upgrade's record and the continuation text moved to the runtime (`Runtime::escalate_stream_recorded`, `stream_continuation`), which the interpreter now calls. The native prompt call, given the stronger model with its sampling and the floor, hands an answer below the floor to it once, and reports the stronger answer's confidence and both answers' tokens. Refused by name: `escalate_to` with role messages, a history, `cacheable`, a `judged` guard, `calibrated` or `with batch`, where the stronger model's request is more than the plain continuation. Test, both tiers: the same selection, upgrade, request and answer; a sure answer is not escalated.
  - [ ] **NS-5c.** The rest answered whole. Done 2026-12-06: a stream of typed items with a clause that needs its whole answer (`Stream<Review>` with a `route`). The call decodes `{"items": [...]}` as the list of its items, unwrapped by the rule the interpreter reads (`corvid_prompt_format::whole_answer_json`), and `corvid_stream_of_items` hands them over one at a time after holding the answer to its limits. A typed stream `with repair` is answered whole too, by the shared rule (`IrPrompt::stream_needs_whole_answer`), and runs natively. Still refused by name: an `ensemble` or `adversarial` streamed prompt, `escalate_to` on a stream of typed items, and a grounded argument. Done 2026-12-17: an `ensemble` on a text stream, voted whole and read as one item, with the same vote and calls recorded on both tiers (`a_streamed_ensemble_votes_before_the_loop_reads_it_on_both_tiers`); on a stream of typed items it stays refused by name until the interpreter runs it ([#856](https://github.com/Micrurus-Ai/Corvid-lang/issues/856)).
- [ ] **NS-6. Streams that leave the agent:** an agent that returns a stream, `yield`, a served route. Split 2026-12-09:
  - [x] **NS-6a. An agent hands a prompt's stream to its caller.** Done 2026-12-09. A native stream is a refcounted value its reader pulls, so returning it needs no producer task: the caller's `for` asks for each item, through any number of agents that pass it on. A stream handed back and never read is dropped and recorded with what it received, nothing. The entry agent cannot print a stream on the command line and is refused there by name, as before. Tests (`native_prompt_streams.rs`, both tiers, leak-checked and replayed): `an_agent_returns_a_stream_its_caller_reads_on_both_tiers` (through two agents, read whole, left early, and dropped unread) and `an_agent_returns_a_stream_of_typed_items_on_both_tiers`.
  - [x] **NS-6b. `yield`.** Done 2026-12-09 (NS-6b-1 to NS-6b-3b). Designed 2026-12-09 in "`yield` in native code (NS-6b)" below: a streaming agent is a coroutine its reader resumes, the mechanism `parallel:` arms use, with no producer task. Slices NS-6b-1 to NS-6b-3 there.
  - [x] **NS-6c. A served route.** Waits on native route handlers. Found 2026-12-09: the built server (`corvid build --target=server`) strips route handlers, answers only GET, and runs the program's entry agent once per request with no arguments, so no route handler runs natively yet, streaming or not. Filed on the roadmap. Built 2026-12-09 as native route handlers NR-4a: a built server streams a route's items as `corvid serve` does; typed stops (a budget, a token limit, a confidence floor, a timeout) answer serve's codes since NR-4b, 2026-12-10.

## A streamed prompt answered whole (NS-5)

```corvid
prompt explain(topic: String) -> Stream<String>:
    with min_confidence 0.7
    with escalate_to careful
    route:
        _ -> fast
    """Explain {topic}"""
```

**What the interpreter does.** A streamed prompt with a clause that needs the whole answer (`route`, `rollout`, `progressive`, `ensemble`, `adversarial`, `escalate_to`, and since 2026-12-06 `cacheable`, a `judged` guard, `calibrated` and `cites strictly`, which a text stream used to skip) is not streamed from the provider. The list is one rule both tiers read, `IrPrompt::stream_needs_whole_answer`. The interpreter makes the whole-answer call, with every clause applied as for any prompt. If the answer's confidence is below `min_confidence` and the prompt names `escalate_to`, it records `StreamUpgrade`, asks the stronger model to continue from the answer so far, and takes that answer. Then it holds the answer to `max_tokens` and `min_confidence` and delivers it as a stream of one item (or, for typed items, of the list's items); a broken limit is the stream's first and only item, a failure.

**The design.**

1. **The whole-answer call is the one native code already makes.** A streamed prompt with such a clause is lowered as `corvid_prompt_call_typed` with the reply type its stream carries (text, or the list of items), so every clause runs through the path that already matches the interpreter.
2. **The call reports what the limits need.** The bridge writes the answer's confidence and its tokens beside the answer, computed as the interpreter computes them: the prompt's declared confidence capped by the reply's, and the provider's completion tokens or the estimate from the answer's text.
3. **Escalation is the runtime's.** `escalate_to` is a second request inside the same bridge call: the runtime records `StreamUpgrade` and sends the continuation text the interpreter sends. The interpreter's `maybe_escalate_stream_result` moves to the runtime and calls it, so the text and the record cannot differ.
4. **A stream of what is already here.** `corvid_stream_of_answer(answer, confidence, tokens, limits)` makes a native stream that holds the answer, or the limit it broke. Its `next` yields the item, or fails as the interpreter's one-item stream does. The loop, the ownership rules and `try` are those of NS-2.

**Alternatives considered.**

- **Stream from the provider and escalate mid-stream.** It is what the clause's name suggests, but it is not what the interpreter does, and a tier that behaved differently would break replay between them. If mid-stream escalation is wanted, it changes both tiers together, as its own proposal.
- **Refuse these prompts natively for good.** A streamed chat prompt that names its model with a `route` is the common case; refusing it keeps most real streamed prompts on the interpreter.

**Across the tiers.** AI: every prompt clause works on a streamed prompt in a compiled service. Backend: one escalation rule and one limits rule for both tiers. Frontend: nothing new; the stream is read by the same loop.

**Not in this slice.** A typed stream `with repair` or a grounded argument (it needs grounded values in a native stream), and streams that leave their agent (NS-6).


## `yield` in native code (NS-6b)

Designed 2026-12-09. A streaming agent makes its stream by running: its body computes, calls models and tools, and `yield`s items between them. Its reader asks for items when it wants them. On the interpreter the body runs in a producer task feeding a channel. Native code has no second task to run a compiled body, and the heap is single-threaded, so the body must run on the native thread, between the reader's requests.

```corvid
agent headlines(topics: List<String>) -> Stream<String>:
    for topic in topics:
        summary = summarize(topic)
        yield summary.title

agent main() -> String:
    out = ""
    for title in headlines(["tides", "moons"]):
        out = out + title + ";"
        if out.length() > 40:
            break
    return out
```

**The design: a streaming agent is a coroutine its reader resumes.** This is the mechanism `parallel:` arms already use (`ffi_bridge/arm_scheduler.rs`, NP-2): compiled code on a stack of its own, on the one native thread, swapped in and out with its own context.

- **Calling a streaming agent opens a generator stream.** The call does not run the body. It makes a native stream value, the same 8-byte heap value a prompt's stream is, holding a coroutine that will run the agent's compiled body with the call's arguments. Each streaming agent gets an entry function that takes its arguments from a buffer, so the stream can start it later.
- **`next` resumes it.** The reader's `corvid_stream_next` resumes the coroutine until one of three things:
  - it yields an item, which `next` answers with;
  - its body returns, and `next` answers that the stream has ended;
  - it returns unwinding a held outage, and `next` raises the outage where the reader asks, as a cut prompt stream does (NS-2).
- **`yield` suspends.** `yield value` lowers to `corvid_stream_yield(value)`, which hands the item out and suspends. The item's ownership passes to the reader, as `next`'s answer is owned by the loop variable today.
- **Waits inside the body nest.** A model or tool call in the body waits through `wait`, like every native wait. On a generator, `wait` suspends the generator with the future, and `next` waits for it through `wait` itself, so the generator's wait becomes its reader's wait:
  - a reader outside any arm blocks;
  - a reader on an arm suspends that arm and lets the others run.

  The coroutine's step is therefore one of: an item, a future to wait on, or the end.
- **Its own context.** While the body runs, its `try ... timeout` deadlines, held outage, observation stacks and agent frames are swapped in, and its reader's are swapped back out: the arm scheduler's `ArmContext`, reused. A budget scope the body opens is its own, and what the body spends is charged to the budgets open where the stream was opened, as a group's arms are charged at the join.
- **Leaving early unwinds the body, never abandons it.** A suspended coroutine's compiled frames hold live values and have no unwind tables, so it is never dropped mid-body. When the stream is dropped before its end (the reader breaks, returns, or never reads), it resumes the coroutine once more with a cancellation held in its slots. `corvid_stream_yield` returns, the body's outage test after it unwinds by ordinary returns, and the ownership pass releases what is live. This is how a cancelled arm stops before a tool call.
- **Pulled, as a prompt's stream is.** No item is computed before the reader asks for it, so `backpressure` has nothing to bound natively, exactly as for prompt streams.

**Alternatives considered.**
- *A producer thread running the body.* The native heap's reference counts are not atomic, and the collector is not thread-aware. Yielded values would cross threads, and the body's live values would be touched while the reader runs.
- *Compiling the body into a state machine* (each `yield` a resumable state, locals lifted into a frame object). This is the classic generator transform, with no second stack. But it must lift every local across every `yield` (loops, `try`, `parallel:` inside the body), rewrite the ownership pass's scopes around them, and repeat for each new statement form. The coroutine reuses a stack switch already tested under arms, the collector and outages, and leaves the body's code unchanged.
- *Run the whole body first and stream its items from a list.* This breaks the point of streaming: the reader would wait for every item, a body that streams forever would never answer, and a reader that leaves early would pay for all of it.

**Slices.**
- [x] **NS-6b-1. Generator streams in the runtime.** Done 2026-12-09: `ffi_bridge/generator_stream.rs` builds each generator on an arm (`arm_scheduler::Arm`), its items passing through a slot `corvid_stream_yield` fills before it suspends (`suspend_for_item`), its waits resumed through `wait`, and a stream let go resuming it with a cancellation. A native stream reads it as `Reading::Generator`, and `corvid_stream_generate(entry, args, argc, counted)` is the entry codegen calls in NS-6b-2. What the body spends is charged where it is read when the body returns; spend as it happens is NS-6b-3. A coroutine-backed stream with the item, wait and end steps, the context swap, and cancellation on drop, driven from Rust closures. Tests:
  - items read in order;
  - waits overlapping with arms;
  - a failure raised at the reader's `next`;
  - a stream dropped mid-body unwinding its body.
- [x] **NS-6b-2. Codegen.** Done 2026-12-09.
  - `streaming_agent::agent_yields` is the one rule for what a streaming agent is. The ownership pass makes such an agent's parameters `Owned`, so its stream keeps every argument until the body runs.
  - `lowering/streaming.rs` compiles each streaming agent's entry, the call that opens its stream through `corvid_stream_generate`, and `yield` through `corvid_stream_yield`. The yield hands over the reference the ownership pass already reads as consumed, as a `return`'s is.
  - The outage expansion tests after each `yield`, which unwinds a body its reader let go.
  - A body that runs off its end returns a null stream.
  - A program that yields starts the runtime.
  - Refused by name until NS-6b-3: a streaming agent with a `@budget` of its own.

  Found while building it: retaining a yielded local a second time leaked one reference per item when the local was a stream loop's item. The both-tier leak check caught it. A streaming agent's entry function, the call that opens its generator stream, and `yield` lowered to `corvid_stream_yield`. Tests on both tiers, leak-checked and replayed:
  - a streaming agent read whole and left early;
  - one calling a model per item;
  - a failure inside it caught by the reader's `try`;
  - a reader on a `parallel:` arm;
  - a generator that yields another stream's pieces.
- [ ] **NS-6b-3. Spend.** A streaming agent's `@budget` and the budgets around its reader see its spend, on both tiers alike. Designed 2026-12-09 in "A streaming agent's spend (NS-6b-3)" below, which found the interpreter's half weaker than this line assumed.

## A streaming agent's spend (NS-6b-3)

Designed 2026-12-09. A budget covers its whole call tree: every paid call made beneath it counts, and the first budget a spend would pass stops the run (`charge_cost` on the interpreter, budget scopes natively). A streaming agent's body is part of the call tree of the code that called it, but it runs later, as its stream is read. What each tier did about that, when this was designed:

- **Interpreter.** The body runs in a fresh sub-interpreter in the stream's producer task.
  - Its `@budget` (`stream_cost_budget`) counts only the cost each yielded chunk carries, which is a relayed prompt stream's declared cost. A model or tool call the body makes is charged to the sub-interpreter's own count, which no budget reads.
  - The sub-interpreter starts with no enclosing budgets, so the budgets around the caller never see the body's spend either.
  - What holds such a program today is the compile-time priced bound (`E0251` and the bound check). That bound is exact only when every call's tokens are bounded.
- **Native (NS-6b-1, NS-6b-2).**
  - The body runs on an arm, which starts with a view of each budget open where the stream was opened. It is held to them as it spends, but its spend reaches those budgets' own counts only when the body ends.
  - A streaming agent with a `@budget` of its own is refused by name.

**The rule, both tiers.** The body's paid calls are charged as they happen, as any call in the caller's tree is:
- to the streaming agent's own `@budget`;
- to every budget open where its stream was opened.

The first budget a call would pass stops the run at that call, which is where the body is when its reader asked for the item that call makes. A yielded chunk's carried cost, a relayed prompt stream's declared cost, is part of the same count: it is charged once, at the yield, as today.

- **Interpreter.** The sub-interpreter starts with the caller's budgets as enclosing budgets, at what had been spent under each when the stream was opened, and with the agent's `@budget` as its own `cost_budget`. So `charge_cost` holds the body's calls to all of them. What the body spends is added to a count the caller shares, an `Arc` the stream holds, so a budget the caller checks after the stream was read sees it, as it sees what a called agent spent. `stream_cost_budget` stays for the chunk costs it already counts, now added to the same count.
- **Native.**
  - The streaming agent's entry opens its `@budget` scope around the body, on the coroutine's own observation stack, so the body's calls are held to it as they happen.
  - After each resume, the spend since the last is charged to the reader's open scopes (`charge_spend`), not only when the body ends. The views the coroutine started with keep it from passing a budget mid-item.
  - The `StreamingAgentBudget` refusal is lifted.

**Slices.**
- [x] NS-6b-3a. Interpreter: the body's calls held to its own and its caller's budgets, and its spend counted where the caller reads it. Done 2026-12-09.
  - The producer's sub-interpreter starts with `budgets_for_callee()` as its enclosing budgets and the agent's `@budget` as its `cost_budget`.
  - What it spends, by its own charges, its called agents and relayed chunk costs, is added to a shared count (`StreamSpend`). The caller folds that count into its `cost_used` before each charge and when its body ends.
  - Tested: `a_streaming_agents_model_calls_are_held_to_its_budget` stops at the call that passes. Without the fix, all three titles were returned.
  - A budget around the reader cannot be tested through a loop: a loop over a stream under any `@budget` is refused at compile time (`E0251`), so a streaming agent's own budget is the case a program reaches. Tests: a streaming agent whose model call per item passes its `@budget`, and one passing its caller's, each stopping at the same item; spend totals after a stream is read.
- [x] NS-6b-3b. Native: the agent's scope in its entry, spend charged per resume, the refusal lifted. Done 2026-12-09.
  - The stream entry opens the agent's `@budget` scope around the body, on the coroutine's observation stack.
  - After each resume, `GeneratorStream` charges the spend since its last charge (`Spend::since`) to the scopes open where its stream is read.
  - `StreamingAgentBudget` is gone.
  - `a_streaming_agents_model_calls_are_held_to_its_budget` stops the interpreter and the binary at the same call; without the entry's scope the binary spends past the budget. Tests: the same programs stopping at the same item on both tiers, leak-checked.

**Not in scope.** Read-ahead. The interpreter's producer may have made the next item's call before the reader asked for it, so on the interpreter a budget can stop one item earlier than its reader read. Native code computes nothing before it is asked. The tests read whole streams or stop at an item both tiers reach.

**NS-6c, a route that serves a stream,** waits on native route handlers: the built server's wrapper runs the native entry agent per request (`server_render.rs`) and no route handler, so there is no native handler whose stream it could serve yet.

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

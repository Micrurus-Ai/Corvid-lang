### A built binary reads a streamed answer

**Why.** A chat application streams. `corvid build` refused every `Stream<T>`, so any program that read a model's answer as it arrived ran on the interpreter only. This is the first native slice of [native streamed prompts](../docs/proposals/native-streamed-prompts.md) (NS-2).

**What was built.** A `Stream<String>` prompt opened by its call and read by a `for` loop:

```corvid
prompt explain(topic: String) -> Stream<String>:
    """Explain {topic}"""

agent main() -> String:
    answer = ""
    for piece in explain("tides"):
        answer = answer + piece
    return answer
```

- **The value** is the runtime's own object, like a tensor: the provider's stream and the meter from NS-1. Dropping it cancels the request.
- **Opening** (`corvid_prompt_stream_open`) sends the request a whole-answer call sends. The conversation code moved out of the prompt bridge into `prompt_conversation.rs` first, as its own commit, so both calls build it once.
- **The loop** asks `corvid_stream_next` for each item. The ownership pass now types a stream loop's variable, so each piece is released like any owned local.

**The decision that mattered: how a stream fails inside a loop.** Considered: (a) stop the program at the failing `next`, and refuse a stream loop in any program with a `try`; (b) a new IR form for "next item or end"; (c) reuse the test every failing call already gets. Chosen (c): the outage expansion puts that test first in the loop's body, and on a held failure `next` hands the body an empty item the test unwinds past. It needs no new IR, the ownership pass frees what is live as it does after any call, and `try` catches a cut stream exactly. (a) would have refused nearly every real program.

**Wider than planned.** A stream in a local works, because prompt calls are hoisted into locals already. A `parallel:` arm reading a stream was to be refused until tested; it is tested and runs.

**Found and fixed.** The interpreter sent a streamed prompt its whole history whatever the model's context window; its two live stream paths now fit the conversation as a whole-answer call does (own commit, both-tier test).

**Found and filed** (roadmap, under native prompt clauses): a stream left mid-answer records no usage on either tier; the default model's declared context window is never applied; the interpreter's live text stream does not apply `cacheable`, a `judged` guard, `cites strictly`, `calibrated` or `with batch`.

**Differs from the interpreter, by design.** A native stream is pulled, one piece per loop step, with no producer reading ahead. A loop that leaves early has asked for nothing more. Events of different prompts can therefore interleave differently; each prompt's own events are in the same order.

**Three tiers.** AI: a compiled service streams a model's answer under the same token limit as the tested program. Backend: one meter and one conversation builder serve both tiers, and a recorded stream replays in the binary. Frontend: nothing yet; serving a stream from a native route is NS-6 and needs the frontend session's review.

**Proof.** Six both-tier tests in `crates/corvid-driver/tests/native_prompt_streams.rs` (pieces, trace with chunk boundaries, replay, a call in the loop body, `break`, `return`, a cut stream under `try`, the token limit, parallel arms, a fitted history), each native run checked for leaks under the collector, and a scan test of what is still refused by name.

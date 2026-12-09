### Generator streams in the native runtime (native streamed prompts NS-6b-1)

**Why.** `yield` in native code was the open part of "Widen native streams" (NS-6). Its design is in [the proposal](../docs/proposals/native-streamed-prompts.md), "`yield` in native code": a streaming agent's body runs as a coroutine its reader resumes, on the one native thread, with the machinery `parallel:` arms already use. There is no producer task, no thread and no state-machine rewrite of the body. This slice builds the runtime half, driven from Rust closures. Codegen is NS-6b-2.

**What changed.**
- **`ffi_bridge/generator_stream.rs`.** A `GeneratorStream` runs its body on an `arm_scheduler::Arm`, so it has its own stack and its own deadlines, held outage, observation stacks and agent frames. Each `next` resumes the body until one of:
  - it yields an item: `corvid_stream_yield` fills the stream's slot and suspends with `suspend_for_item`;
  - it waits: the reader waits through `wait`, so a reader on an arm lets the others run;
  - it returns: the stream has ended, or the body's held outage is raised in the reader with `raise_outage`.
- **Letting go.** A stream let go resumes its body with a cancellation, which `corvid_stream_yield` holds, so compiled code unwinds by ordinary returns. The cancellation stays the body's: it runs on swapped slots and is never raised in the reader.
- **Small openings.** The arm scheduler opens `Arm::new`, `resume`, `polled_as_arm` and `ended` to the crate, and adds `suspend_for_item`. The native stream object gains `Reading::Generator`, and `corvid_stream_generate(entry, args, argc, counted)`, which codegen will call.
- **Spend.** What the body spends is charged where it is read when the body returns. Spend charged as it happens, for budgets on both tiers, is NS-6b-3.

**Found building it.** A body that builds a timer before it waits needs the runtime's context, as an arm's does. The generator enters it only for an outermost reader, because a guard taken inside an arm would outlive the reader's own suspension.

**Proof.** Four tests in `generator_stream.rs`:
- items read in order, with nothing computed before it is asked for;
- a stream let go unwinding its body by its own return, the cancellation not leaking to the reader;
- a body's tool failure raised in the reader, not as a cancellation;
- a reader on a `parallel:` arm whose generator's wait overlaps the other arm's (counted, not timed).

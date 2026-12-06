### A run that leaves a stream early replays

**The defect.** A loop that breaks or returns out of a streamed answer drops the stream. The runtime recorded a stream's result only when its last chunk arrived, so such a run's trace held a model call with no result, and replaying it failed: "the trace holds no result for the streamed prompt". Deterministic replay is one of the guarantees Corvid is built on, and any program that stops reading a stream early broke it. The usage ledger had no entry for the request either. Found while building native streamed prompts, filed as a usage gap, and found to be a replay failure when the early-exit test was given a replay step.

**What changed.** The state a live stream records from (`StreamRecording` in the runtime's streaming call) now acts when it is dropped unfinished. It writes what was received, with the chunk boundaries so far, as the call's result, and it records the call in the usage ledger with no tokens. A replay serves the same pieces at the same boundaries, and the loop leaves where it left before. One implementation covers the interpreter, native code, a served stream whose client disconnects, and any future reader.

**Decisions.**

- **Record the partial answer as an ordinary result, not a new event.** A new trace event would need every reader of traces taught about it. The result with its boundaries is exactly what replay needs, and the answer being shorter than the model would have written is visible in the run: the loop left.
- **Record no tokens rather than an estimate.** The provider reports a stream's tokens on its last chunk, which never came. The ledger already has a truthful form for that: a billed call with no reported tokens is a call whose cost is unknown. An estimate would be better for budgets but neither the ledger nor the trace can mark a figure as estimated today; that is filed, and no unmarked estimate is written into a cost record.
- **A stream that fails still records no result,** as before: a failure is not an answer.

**Three tiers.** Backend: replay holds for a run that stops reading a stream. AI: an abandoned request is visible in the ledger. Frontend: a served stream whose client disconnects is recorded the same way.

**Proof.** The both-tier early-exit test (`break` and `return`) now records the native run and replays it with no model, reading the same pieces. It failed before the fix with the message above.

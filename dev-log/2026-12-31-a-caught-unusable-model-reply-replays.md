# A run that caught a model's unusable reply replays

A review finding from when a model's non-finite answer became an unusable reply that `try` catches. Three kinds of call can answer a NaN or an infinity, and a program can catch each one: a local model (`call_model`), an embedder (`embed`) and a reranker (`rerank`). The failure returned before the call's `model_result` was written, because JSON cannot hold such a number. So the trace held a `model_call` with no result. Replay expects a result after each call, and it stopped with a divergence at the next event of a run that caught the failure and finished.

## What changed

- `TraceEvent::ModelResult` has an optional `unusable: { model, message }`. It records why the reply could not be used, in place of outputs, which are then empty. The model is the failure's own, because an embedder's failure names the encoder file and its call is traced as `name.embed`. The message is Corvid's sentence (`ModelError::NotFinite`), which names the output and the position and never quotes a provider.
- `Runtime::recording_an_unusable_reply` (`runtime/unusable_replies.rs`) writes that result. `call_model`, `embed` and `rerank` call it; it is one place, not three copies. The other four kinds of model call (tokenizer, transcription, speech and media generation) never give an unusable reply: their answers are counts, text, times read from JSON, and bytes. Their results are written as before.
- Replay gives the call the recorded failure (`LocalModelUnusable`, an `Unusable` outage), so `try` takes the same path. Differential replay runs the model again, as it always does. A result that records both outputs and an unusable reply is refused, not read one way or the other. A mutation of an unusable result is refused, since there are no outputs to replace.

## Why the schema version stays at 3

The field is optional, written only when a reply was unusable, and read as absent from every earlier trace. That is how `backend`, `output_schema` and `output_type` were added without a version change. A usable result is written byte for byte as before, which a test holds.

An older Corvid reading a new trace ignores the field and sees a result with no outputs. From reading the code, not run: its `rerank` and `embed` replay stops at that call ("the recorded call has 0 answers"). Its local model call is given no outputs, and the program then reads none where it expects them. Neither replays the run correctly, and neither did that Corvid with the result missing altogether. Moving to version 4 would make such a reader refuse the whole trace up front (`validate_supported_schema`), including every trace whose replies were all usable. The version stays, and this is said here and in the release note.

## Tested

On macOS:
- `corvid-runtime`'s `model_calls` tests (12), three of them new:
  - A caught unusable reply is recorded with its model and words, the next call runs, and replay gives the same failure and then the recorded outputs without building the model. Without the recording, the trace has no result for the first call.
  - A usable reply is written with no `unusable` key, and a result written the old way reads as usable.
  - A result that records both is refused.
- `reranker_imports`' `a_score_that_is_not_finite_is_caught_by_try` now traces the caught run and replays it to the same answer. Without the recording, replay stops with a divergence. It runs on the interpreter: native code refuses `rerank` by name today, as that test already says.
- `local_embeddings`, the trace schema's tests, the runtime's replay tests and `cargo check --workspace --all-targets`.

## Not tested

- A caught unusable reply from `embed` replayed end to end; it shares the recording and the replay with `rerank` and `call_model`.
- Windows and Linux, which CI runs.

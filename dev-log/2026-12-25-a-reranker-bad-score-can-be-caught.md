# A reranker's bad score can be caught

Market-readiness item 353, found with #1255 (item 317).

## What was wrong

A local reranker whose score was NaN or an infinity stopped the run with `LocalModelFailed`, which is not an outage, so `try ranker.rerank(...) else fallback` could not catch it and the author's fallback never ran. A local ONNX model that answers with a number that is not finite has given `LocalModelUnusable` since #1255: an unusable reply, which `try` catches and `on error retry` asks again. Two local models that fail the same way were handled two ways. A local embedding model whose vector was not finite had the same weakness.

## What changed

- **One failure in the model library.** `corvid_models::ModelError::NotFinite { path, what }` is what the reranker (`RerankerModel::score`) and the embedding model (`SentenceEncoder::embed`) give when their answer holds a number that is not finite. It used to be `RunFailed`, the same failure as a broken file.
- **One mapping in the runtime.** `corvid-runtime/src/runtime/local_model_errors.rs::local_model_error` makes `NotFinite` a `LocalModelUnusable` (an `Unusable` outage) and every other model failure a `LocalModelFailed`. `Runtime::rerank` and the local embedder both call it. Native code reaches the embedder through `Runtime::embed`, so a built program gets the same failure with no change to native code.
- **Test models that misbehave on purpose.** `TinyCrossEncoder` and `TinySentenceEncoder` take `infinite_word`: a word whose weight or vector is infinite.
- The message names what was not finite: ``model `ranker.rerank`: the model `models/reranker` gave a score (inf) for passage 2 that is not a finite number, which no Float can hold``.

## Decisions

- **Treated the same way as ONNX.** The owner's answer on #1232 was that a local model's non-finite output is an unusable reply that can be retried. A reranker and an embedding model are local models running ONNX underneath, so the same answer applies. A model that cannot run at all (a missing file, an input that does not fit) stays `LocalModelFailed`, which no retry mends.
- **The model library says what happened; the runtime decides what a program may catch.** A separate `ModelError` variant keeps the two apart, and one runtime function decides for every local model that uses it, so the next model kind cannot drift.
- **Replay is unchanged.** A non-finite score is never recorded (the result is traced only after the check), so a replay never meets one.

## Found

- The local embedding model had the same weakness; fixed here through the same function, with its own test.

## Tested

In WSL, with `--features local-models` (driver) and `--features onnx,tokenizer` (models):

- `corvid-models` `reranker_folders::a_score_that_is_not_finite_is_its_own_failure`: the score is `NotFinite`, naming passage 2; a finite score is unchanged.
- `corvid-driver` `reranker_imports::a_score_that_is_not_finite_is_caught_by_try`: `try ranker.rerank(...) else []` runs the fallback; without `try` the run stops with the sentence above; with the ordinary model the ranking is unchanged. Failed before the fix (the run stopped).
- `corvid-driver` `local_embeddings::a_vector_that_is_not_finite_is_caught_by_try`: `try` runs the fallback; a finite vector is unchanged; without `try` the interpreter and a built program stop with the same sentence. Failed before the fix.
- The other tests in `reranker_imports`, `local_embeddings`, `reranker_folders` and `sentence_encoder_folders` still pass.

## Not tested

- A reranker in a built program: native builds refuse `rerank` by name ("native calls of reranking models are planned"), and refuse `try ... else` by name, so neither `try` half can run natively yet. The native embedding half is tested without `try`, as the same stop.
- `on error retry` around a non-finite score: it uses the same outage kind as the ONNX case, which #1255 tested.
- The full CI suite has not run locally.

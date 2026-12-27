# A `Float` too large for a `Float32` stops

Market-readiness item 331, found 2026-12-23 writing the proposal for 317 (#1255, `docs/proposals/float-arithmetic-stops-on-nan-or-infinity.md`).

## What was wrong

`Tensor.float32(values, shape)` narrowed each `Float` with `as f32` (`crates/corvid-models/src/tensor.rs`), so `1e39` became an infinity with no word, while `Tensor.int32` refuses an `Int` past `Int32`. Since #1255 a `Float` is always finite and arithmetic that would make one that is not stops the run; this was the one other way a program could make an infinity.

## What changed

- **One function**, `corvid_models::float32_of(f64) -> Result<f32, String>`: the nearest `Float32`, or ``Float overflow: `1e39` does not fit in a Float32 (the largest is 3.4028235e38)``. A value that is not finite (only a host or a model can hand one in) is "a Float that is not a finite number", #1255's words for that case.
- **`TensorValue::build`** calls it. The interpreter (`corvid-vm/src/interp/tensor.rs`) and native code (`corvid_tensor_new` in `ffi_bridge/tensor_object.rs`) already both call `build`, so neither needed an edit: the interpreter stops with the message as before for `Int32`, and native code stops through `runtime_trap` (or holds it in a library).
- **Every other place a `Float` became a `Float32`** now calls the same function:
  - `TensorValue::from_json` (trace replay and `T.from_json`): it already refused an overflow, by filtering the infinity, with "holds a value of another type"; it now says the overflow sentence.
  - `text_model::floats`, a model's `Float64` output read as `Float32`.
  - `rag/embedders.rs`, an embedding service's numbers: an overflow is `AdapterFailed`, where it was an infinity.
  - GGUF metadata read as `Float32` lists (`gguf/metadata.rs`).
- **Found on the way, fixed here:** `embedding_column::parse_vector_text` read pgvector's text with `parse::<f32>()`, which turns `1e39` into an infinity and accepts `inf` and `NaN`. It still reads `f32` directly (so a value `vector_text` wrote reads back exactly, which a read through `f64` would not promise) and now refuses any value that is not finite.

## Decisions

- **The sentence follows #1255's.** "Float overflow: … does not fit in a …" with the largest value, as `1e308 * 10.0` says for a `Float`. The error kind is the one the tensor constructors already use for their refusals on each engine (`Int32` past its range is the same path), not a new one.
- **Overflow is decided by the rounding, not by comparing with `f32::MAX`.** A value a little past `f32::MAX` that rounds to it under round-to-nearest is kept, as IEEE narrowing does; only a value that rounds to an infinity is refused.
- **Underflow rounds**, to a subnormal or `0.0`, as the owner's 0.2.7 decision for `Float` arithmetic says.
- **Where it lives.** In `corvid-models`, beside the tensor type; `corvid-models` does not depend on `corvid-ast`, and every caller already depends on `corvid-models`.
- Native code calls the runtime's `TensorValue::build`; no edit in `corvid-codegen-cl` or `ffi_bridge` was needed.

## Three tiers

The backend refuses the value once, in the one function. Every tier that builds or reads a `Float32` tensor (a program on either engine, a `from_json` of a request body, an assistant's tool call that carries a tensor) gets the same refusal and sentence. Nothing for the interface yet: a `Float32` tensor is not a form field.

## Tested

See the pull request for the runs. Tests:

- `parity/tensors.rs::a_float_past_the_largest_float32_stops_and_a_tiny_one_rounds_to_zero`: `1e39` and `-1e39` stop with the sentence on the interpreter and as a built program; `3.0e38`, `1e-50` (to `0.0`) and `-3.0e38` convert on both.
- `corvid-models` unit test `a_float_past_the_largest_float32_is_refused_and_a_tiny_one_rounds` (the function, `build` and `from_json`).
- `corvid-runtime` unit test `a_stored_vector_past_the_float32_range_is_refused_not_made_infinite`.
- `corvid-driver/tests/tensor_json.rs` now expects the overflow sentence from `T.from_json`.

## Not built

- `sentence_encoder.rs` and `rag/index.rs` narrow values that cannot leave the `Float32` range (a mean of `Float32`s, a normalised vector, a cosine); left as they are.

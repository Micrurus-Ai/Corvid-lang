### A native binary runs each model on the backend its `corvid.toml` chooses (NL-7)

A model `corvid.toml` put on ONNX Runtime (for CoreML or CUDA execution providers) or a GGUF model on llama.cpp was refused natively, so the program ran on the interpreter. A native binary now opens each model on the backend chosen for it.

**How:**
- **Moved to one place:** the driver's model opening with a chosen backend (the format and backend dispatch, `on_backend`, the refusal for a backend chosen for a tokenizer or embedding folder) moved verbatim to `corvid_types::open_model_on_chosen_backend`, beside `CorvidConfig`. The driver's model loading and the runtime's `open_models` both call it, so a choice the checker accepted is the choice the binary makes, and a refusal reads the same in both.
- **At startup:** the runtime reads the `corvid.toml` that `corvid build` already copies beside a binary (and beside a library, NL-5), with `library` resolved relative to it as the driver resolves it. An operator can point a deployed binary at the machine's own ONNX Runtime library by editing that file.
- **Refusals:** a choice the binary cannot honor stops it before it runs (in a library, the refused start of LF-2b), never a silent fall-back to the built-in engine. A model on another backend can round differently, so the backend is part of what the program was checked against.
- **Tier picker:** `native_ability` no longer refuses a model for its chosen backend.

**Docs:** the local models reference still said "Native builds do not call models yet", wrong since NL-2. It now links to the native section, which documents the backend choice.

**Proof:**
- `a_native_binary_applies_the_backend_its_corvid_toml_chooses`: the binary answers `[14.0,26.0]` on the default engine, then refuses at startup with the checker's own message ("names no backend") once the `corvid.toml` beside it names `tensorrt`.
- With `--features onnxruntime`, which CI's ONNX Runtime job builds, `a_native_binary_runs_a_model_on_onnx_runtime` gives tract's answer on ONNX Runtime.

### Native prompts answer from a local GGUF model (NL-4)

A prompt routed to a local GGUF model, `route: _ -> local_chat`, ran only on the interpreter. Native prompts now honour an unconditional route and refuse every clause they don't support, by name ([the prompt clauses entry](2026-12-03-native-prompt-clauses.md)). So the remaining step was to give native code the model itself.

**Now:** a GGUF model the program's own file imports is embedded, placed beside the binary and registered at startup as the local adapter prompts route to (`register_opened_embedders` now registers language models too), as the interpreter registers it. A model on llama.cpp, chosen in `corvid.toml`, is refused natively by name; the native binary runs candle.

**Proof:** `a_native_build_answers_a_routed_prompt_with_the_local_model` (engines on): the native answer is the interpreter's, word for word. The local language-model (16), embedding (6) and tokenizer (8) tests and a clean workspace check pass. `rerank` is NL-3d: `Ranked` comes from table searches, which are not native yet.

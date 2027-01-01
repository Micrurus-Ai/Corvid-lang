# Unsafe blocks in media calls, failures, streaming agents and text rules say why they are sound

Item 30 of the market-readiness list. Five more files in `ffi_bridge/` note every `unsafe` block and deny an undocumented one:

- `media_exports.rs`, `voice.speak(text)` and `artist.draw(prompt)`: 4 blocks.
- `last_failure.rs`, how a library's host reads the failure of its latest call: 4 blocks.
- `generator_stream.rs`, a streaming agent's body: 4 blocks, 3 of them in its tests.
- `text_rule.rs`, the `not_blank` rule: 3 blocks, 2 of them in its test.
- `rule_refusal.rs`, a refused value's sentence: 3 blocks.

The task codes NL-5 and LF-3c are gone from the comments touched. Nothing a program does changes.

## Tested

- `cargo clippy -p corvid-runtime --lib --tests`: no undocumented block in the five files; the only errors are item 802's two, which main has too.
- `cargo check --workspace --all-targets`: clean.
- `cargo test -p corvid-runtime --lib`: 1366 passed.
- `speech_synthesis` (5), `native_prompt_streams` (26), `a_program_that_fans_a_stream_out_builds` (1), and the runtime's `cdylib_catalog` (35), which reads a library's failures through `corvid_last_failure`. All passed.

## Not tested

- Windows and Linux builds; CI runs them.
- `artist.draw` in a built program: no test builds one here.

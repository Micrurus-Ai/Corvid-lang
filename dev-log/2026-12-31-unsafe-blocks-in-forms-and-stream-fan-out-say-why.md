# Unsafe blocks in forms and stream fan-out say why they are sound

Item 30 of the market-readiness list, two more files.

## What changed

- `ffi_bridge/form_exports.rs`: every `unsafe` block has a safety note, and the file denies an undocumented one. Its two private readers of a Corvid string (`json` and `text`) gained a `# Safety` section.
- `ffi_bridge/stream_fan_out.rs`: the same. Five private helpers (`release_items`, `release`, `list_of`, `read_all`, `fair_round_robin`) were safe functions whose blocks relied on what their callers passed. Each is now an `unsafe fn` that says what it needs, and each caller says why it meets that. This is the stronger form item 30 names for such helpers. Nothing they do changed.

## Tested

- `cargo clippy -p corvid-runtime --lib` reports no undocumented block in either file.
- `cargo test -p corvid-runtime --lib`: 1354 passed.
- `cargo test -p corvid-codegen-cl --test parity stream_fan_out`: 12 passed, on both engines.
- `cargo test -p corvid-driver --test action_forms`: 13 passed.

## Not tested

- Builds on Windows and Linux; CI runs them.
- Nothing under `corvid serve` changes, so no server test was run.

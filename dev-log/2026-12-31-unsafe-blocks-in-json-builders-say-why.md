# Unsafe blocks in JSON builders say why they are sound

Item 30 of the market-readiness list. `ffi_bridge/json_builder_exports.rs`, the native side of std:json's builder calls: each of its 10 `unsafe` blocks has a safety note, and the file denies an undocumented one. Nothing a program does changes.

## Tested

- `cargo clippy -p corvid-runtime --lib` reports no undocumented block in the file; the only errors are item 802's two, which main has too.
- `cargo test -p corvid-runtime --lib`: 1364 passed.

## Not tested

- Windows and Linux builds; CI runs them.

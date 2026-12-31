# Unsafe blocks in the built server's routes say why they are sound

Item 30 of the market-readiness list, one more file.

## What changed

- `ffi_bridge/route_runner_exports.rs`, which reads a built server's request into the handler's `path`, `query`, `body` and `actor` and writes its answer: each of its 30 `unsafe` blocks has a safety note, and the file denies an undocumented one. Each note names the `# Safety` promise of the function it sits in, which is already written down.
- A line of the file's opening doc that held only a `.` is joined to the line before it.

Nothing a program does changes.

## Tested

- `cargo clippy -p corvid-runtime --lib` reports no undocumented block in the file. The only errors are the two already filed as item 802 in `catalog_c_api/mod.rs`, which main has too.
- `cargo test -p corvid-runtime --lib`: 1354 passed.

## Not tested

- The built server's own tests were not run: the change is comments and the lint attribute, and CI runs them.
- Builds on Windows and Linux; CI runs them.

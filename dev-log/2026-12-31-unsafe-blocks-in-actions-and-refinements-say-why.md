# Unsafe blocks in actions and refinements say why they are sound

Item 30 of the market-readiness list, two more files.

## What changed

- `ffi_bridge/action_endpoint_exports.rs`, which reads a built server's action input and writes its answer: each of its 13 `unsafe` blocks has a safety note, and the file denies an undocumented one.
- `ffi_bridge/refinement_hold.rs`, which stops or holds a value outside its `where` rule: the same, for its 12 blocks. Four of its six functions passed `place` on to `StopPlace::at` without saying in their `# Safety` sections that it must be 0 or a record the compiler wrote; each now says so. A task code is removed from its comments.

Nothing a program does changes.

## Tested

- `cargo clippy -p corvid-runtime --lib` reports no undocumented block in either file. The only errors are the two already filed as item 802 in `catalog_c_api/mod.rs`, which main has too.
- `cargo test -p corvid-runtime --lib`: 1354 passed.

## Not tested

- The built server's and the parity tests, and the Windows and Linux builds, were not run locally; CI runs them.

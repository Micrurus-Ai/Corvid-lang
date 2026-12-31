# Unsafe blocks in typed JSON say why they are sound

Item 30 of the market-readiness list. `ffi_bridge/typed_json.rs` is the code that builds and reads native values for `T.from_json`, `value.to_json()`, every runtime call's answer, and every value the built server reads or answers. It held the most `unsafe` blocks of any file: 80 without a note.

## What changed

- Every `unsafe` block has a safety note, and the file denies an undocumented one.
- The notes rest on two written promises:
  - `cached_plan` gained its `# Safety` section: the plan's bytes stay valid and unchanged for the program's lifetime.
  - `NativeValues::typeinfos` now says what every reader of native values relies on: the typeinfo table covers every shape the plan names, and every slot a read is handed is a live value of the type being read. The root is promised by each entry point; every slot below it is read out of a live value by its type's layout.
- `slot_at` gained its `# Safety` section.
- Task codes are removed from the file's comments.

Nothing a program does changes.

## Tested

- `cargo clippy -p corvid-runtime --lib` reports no undocumented block in the file. The only errors are the two already filed as item 802 in `catalog_c_api/mod.rs`, which main has too.
- `cargo test -p corvid-runtime --lib`: 1354 passed.

## Not tested

- The parity, driver and server tests were not run locally: the change is comments and the lint attribute, and CI runs them.
- Builds on Windows and Linux; CI runs them.

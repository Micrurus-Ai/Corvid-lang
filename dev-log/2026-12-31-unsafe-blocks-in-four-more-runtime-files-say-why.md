# Every unsafe block in four more runtime files says why it is safe

## What changed

Four more files in `crates/corvid-runtime/src/ffi_bridge/` deny `clippy::undocumented_unsafe_blocks` in their own source, and every `unsafe` block in them says what it relies on:

| File | Blocks |
|---|---|
| `bytes.rs` | 22 |
| `time.rs` | 47 |
| `prompt_stream_object.rs` | 32 |
| `table_exports.rs` | 24 |

`bytes.rs`'s `write_decoded` and `table_exports.rs`'s private `table_write` gained `# Safety` sections, so their blocks have a contract to point to. CI's clippy step on the runtime, added with `strings.rs`, now holds these files too.

Task codes were removed from the comments of `time.rs`, `native_scalar.rs` and `prompt_stream_object.rs`.

Readiness item 30 says what is done and what is next.

## Found on the way

- **Readiness item 804:** reading a stream's next item borrows it mutably across a wait for a chunk. No rule was found that keeps one stream out of two parallel arms, so two arms could alias that borrow. The block's safety note said so and pointed to the item. #1750 has since fixed it: a reader takes the stream's turn before the borrow, and the note now says why that makes the borrow sound.
- **Safe functions that rely on their callers:** `time.rs`'s private parse helpers (`duration_of`, `instant_of`, `zone_of`, `zoned_of`) and `prompt_stream_object.rs`'s `stream_of_list` are safe functions whose unsafe blocks rely on what their callers pass. Their notes say so. Making them `unsafe fn` is a code change, recorded on item 30.

## Tested

- `cargo clippy --locked -p corvid-runtime --lib --tests -- -A clippy::all` passes with every file's deny. For each file, removing one safety note made it fail.
- `cargo test -p corvid-runtime --lib` passes.
- The notes were written by reading each callee's contract. Where the reason is only that the caller passes a live value, the note names the `# Safety` section that says so.

## Not tested

- Nothing runs differently: only comments, docs and lint attributes changed.

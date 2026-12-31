# Every unsafe block in the runtime's strings says why it is sound

Market readiness 30: the runtime's `unsafe` blocks do not say why they are sound. Counted again today with clippy's `undocumented_unsafe_blocks`, 720 blocks have no safety comment. Nearly all of them are in `ffi_bridge`, the code compiled programs call.

## What changed

- **`ffi_bridge/strings.rs`**: every `unsafe` block says what makes it sound, including the one in its tests. Its two `unsafe` functions that had no contract now say what a caller must hold. The file denies the lint in its own source, so a new block without a comment is refused.
- **CI holds it.** No workflow ran clippy, so a `deny` in a file would have held nothing. The `workspace-check` job now runs `cargo clippy -p corvid-runtime --lib --tests -- -A clippy::all`. Every lint the crate does not deny in its own source is allowed, so the step fails only where a file opted in. Each file documented later is held the moment it adds the line, and the crate-wide deny comes once the last file is done.

## Read while writing the comments

- `string_from_static_str` takes a borrowed `&str` and makes an immortal string. That would be a use-after-free if the C side kept the pointer. It does not: `corvid_string_from_static_bytes` copies the bytes into an allocation of its own (`runtime/strings.c`).
- `corvid_list_join_strings` reads a list's length from its first word. Both list layouts begin with the length (`runtime/list_layout.h`), so this is sound for either.

## Found and filed

Readiness 802:
- Two `catalog_c_api` entry points read raw pointers without being marked `unsafe`; clippy refuses them (`not_unsafe_ptr_arg_deref`).
- `corvid_string_into_cstr` panics on a string holding a NUL byte. The panic cannot leave an `extern "C"` function, so a library's host aborts with Rust's words, not a failure handed back.

## Tested

On macOS:
- The new step passes. With the test module's comment removed it fails on that block, so it holds tests as well as the library. `--lib` alone did not.
- The runtime's string tests pass.

## Not tested

- The step on CI's runner, which this pull request's run is.
- No behaviour changed: only comments, documentation and the CI step.

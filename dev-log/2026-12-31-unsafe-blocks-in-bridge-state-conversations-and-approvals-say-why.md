# Unsafe blocks in the bridge's state, prompt conversations and approvals say why they are sound

Item 30 of the market-readiness list. Three more files in `ffi_bridge/` deny an undocumented `unsafe` block:

- `state.rs`, the runtime's process-wide state: its blocks were already noted, so it only gains the deny.
- `prompt_conversation.rs`, the conversation a native prompt call sends: 7 blocks.
- `approval_exports.rs`, an `approve` statement and a `cites ... strictly` check in a built program: 7 blocks.

## Made stronger on the way

- `approval_exports.rs` had no module doc, and its two exported functions had no doc and no `# Safety` section, though both are `unsafe`. Each now says what it does and what its caller must promise. The file also began with a byte-order mark, now gone.
- `native_trace::decode_trace_values`, which both prompt conversations and approvals call, had no `# Safety` section either. It now says what `values_ptr` must hold. Its own file, `native_trace.rs`, is still to be done.
- Task codes left in comments (LF-1, LF-2b) are gone.

Nothing a program does changes.

## Tested

- `cargo clippy -p corvid-runtime --lib`: no undocumented block in the three files; the only errors are item 802's two, which main has too.
- `cargo check --workspace --all-targets`: clean.
- `cargo test -p corvid-runtime --lib`: 1364 passed.
- `a_failed_citation_check_can_be_caught` (3), `a_built_program_sends_an_image` (1), `an_optional_image_and_a_list_of_images_are_seen` (1), `a_route_and_an_approval_refuse_alike` (2), `an_approval_does_what_comes_before_it_once` (7). All passed.

## Not tested

- Windows and Linux builds; CI runs them.

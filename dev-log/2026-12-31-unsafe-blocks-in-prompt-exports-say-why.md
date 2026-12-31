# Unsafe blocks in prompt_exports say why

Readiness item 30, continued: each of the 50 `unsafe` blocks in `ffi_bridge/prompt_exports.rs` names the invariant it relies on, and the file denies an undocumented one. The Safety section of `corvid_prompt_call_typed` now states what its caller guarantees for the messages, functions, place and answer-facts pointers those blocks read.

The notes were written before #1727 removed the file's private `fail` function. Folding them onto main dropped that function's note and added one for the closure that replaced it, which writes the zero bits to the same `payload`. Three task codes were removed from the file's comments, and one from `bytes.rs`'s heading.

## Tested

- The runtime clippy step passes with every file of this pull request denying undocumented blocks. The pull request lists the other checks.

## Not tested

Comments only, so no behaviour changes. No program was run.

# A runtime error found in the C runtime ends its run

Backend and AI roadmap: "A runtime error raised in the C runtime ends a built server's run without ending its record", filed with #1263.

## What changed

- `corvid_list_bounds_error`, `corvid_refinement_violated_int` and `corvid_refinement_violated_text` moved from `runtime/lists.c` and `runtime/strings.c` into Rust (`ffi_bridge/outage.rs` and `ffi_bridge/refinement_hold.rs`). Each ends through `outage::stop_program`, as every runtime error raised in Rust has since #1263. So a built server's run that reads a list past its end, or builds a value that breaks its rule, ends its own activity entry and charges it, and a stream is failed by the runner.
- The words are unchanged: the interpreter's sentence for a list read past its end, and the rule's message with the value shown as JSON text. The C code escaped text by hand "as serde_json escapes them". Now the stopping and holding handlers share `text_refusal`, which uses serde_json, so the escaping has one implementation.
- The code generator is unchanged: it calls the same symbols, and the C definitions are gone, so nothing is defined twice.

## Narrowed, and filed

- The C runtime's allocator still stops with `exit(1)` or `abort()` when memory runs out, and on its own internal faults. These are not a program's errors, and ending a run through Rust allocates, which is not safe once memory has run out. Filed on the backend and AI roadmap with what stronger looks like: a stop that does not allocate, prepared before the run.

## Tested

- `an_actions_stream_is_sent_alike_on_both_servers` gained two streams: one reads a list past its end, and one builds a record whose text breaks its rule (with quotes in the value). Before the change it failed, because the built server's entries had no `cost_usd`. After it, both servers answer and record the calls the same way.
- Driver tests that read these messages all pass (15 files): `native_run_time_errors`, `refinements_hold`, `calc_refinements`, `alias_refinements`, `text_that_is_not_blank`, `a_built_in_rule_says_the_authors_words`, `native_forms`, `native_table_writes` and others. CLI tests that compare refusals on both servers all pass: `a_refusal_says_one_sentence_on_both_servers`, `a_ruled_parameter_is_refused_alike_on_both_servers`, `serve_calc_rules`, `native_routes` and others.
- The runtime's `cdylib_catalog` (31 tests), in which a library holds a broken rule for its host, and its `ffi_bridge` library tests (53) pass. `cargo check --workspace --all-targets` is clean.

## Not tested

- A stop for lack of memory, which is not changed.

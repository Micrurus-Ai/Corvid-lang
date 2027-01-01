# Every unsafe block in the runtime's native bridge says why it is sound

Item 30 of the market-readiness list. The last 19 files in `ffi_bridge/` now note every `unsafe` block, and `ffi_bridge/mod.rs` denies an undocumented one for the whole module, so a file added to the bridge later is held too, not only the files that name the lint.

The 19: `action_caller_exports.rs`, `agent_frame_exports.rs`, `atomic_exports.rs`, `budget_exports.rs`, `build_mark.rs`, `declared_risk.rs`, `durable_job.rs`, `held_run_exports.rs`, `http_exports.rs`, `io_exports.rs`, `library_float_arguments.rs`, `mod.rs`, `number_text.rs`, `row_scope.rs`, `rule_budget.rs`, `rule_to_ask.rs`, `run_progress_exports.rs`, `start_tables.rs` and `upload_route_exports.rs`. Most read a live Corvid string their caller promises; seven were already noted and gain only the deny.

Made stronger on the way: `number_text.rs`'s `write_into` was an `unsafe fn` with no `# Safety` section; it now says the buffer must be writable for `capacity` bytes and apart from the text. Nothing a program does changes.

## What is left

Counted with the lint as a warning over the runtime's library and tests: 57 undocumented blocks in its other source files (`catalog_c_api/tool_bridge.rs` 18, `native_trace.rs` 17, `python_plugin.rs` 10, the rest of `catalog_c_api/` 7, `abi.rs` 2) and 77 in its integration tests. Item 30's text says so.

## Tested

- `cargo clippy -p corvid-runtime --lib --tests -- -A clippy::not_unsafe_ptr_arg_deref`: finishes, so no undocumented block is left in `ffi_bridge/`, in the library or its unit tests. Without the allow, the only errors are item 802's two, which main has too.
- `cargo check --workspace --all-targets`: clean.
- `cargo test -p corvid-runtime --lib`: 1366 passed.
- `a_built_program_checks_its_tables_before_it_starts` (4), `a_row_that_cannot_be_shown_is_marked_alike_on_both_engines` (1), `declared_approval_risk` (2), `a_request_carries_the_limit_its_budget_counts` (1), and the runtime's `cdylib_catalog` (35). All passed.

## Not tested

- Windows and Linux builds; CI runs them.

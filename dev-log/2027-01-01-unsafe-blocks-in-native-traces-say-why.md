# Unsafe blocks in a built program's trace say why they are sound

Item 30 of the market-readiness list. `native_trace.rs`, which reads the values compiled code passes for a run's start and end back into the JSON the interpreter records, notes its 17 `unsafe` blocks and denies an undocumented one.

Made stronger on the way:

- The file had no module doc; it has one now.
- `corvid_trace_run_started` is an exported `unsafe` function with no doc and no `# Safety` section; `decode_slot_json` and `borrow_descriptor_string` are `unsafe` functions with no `# Safety` section. Each now says what its caller must promise: which strings are live, and that each slot holds a value of the kind its tag names.

Nothing a program does changes.

## A count corrected

The previous slice's text for item 30 said the rest of `catalog_c_api/` had 7 undocumented blocks. Counted again, it has 10 (`grounded_bridge.rs` 4, `mod.rs` 4, `invoke_matrix.rs` 1, `approval_bridge.rs` 1): I added the files wrong. Item 30 now says 41 are left in source files other than the bridge and this one, `corvid-abi`'s `embedded.rs` among them, and 77 in the runtime's integration tests.

## Tested

- `cargo clippy -p corvid-runtime --lib --tests -- -A clippy::not_unsafe_ptr_arg_deref`: finishes; without the allow, the only errors are item 802's two, which main has too.
- `cargo test -p corvid-runtime --lib`: 1369 passed, the file's own three decoder tests among them.
- `native_connectors` (10), which builds programs and reads each run's start from its trace; `a_refused_caller_leaves_the_same_trace_on_both_servers` (1), `c2_trace_integration` (2), `large_trace_values` (1), `an_imported_record_keeps_its_secret_out_of_the_trace` (3). All passed.

## Not tested

- Windows and Linux builds; CI runs them.

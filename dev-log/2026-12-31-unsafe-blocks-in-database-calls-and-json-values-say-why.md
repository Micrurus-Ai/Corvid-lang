# Unsafe blocks in database calls and JSON values say why they are sound

Item 30 of the market-readiness list. Three files in `ffi_bridge/` now note every `unsafe` block and deny an undocumented one:

- `db_exports.rs`, the native side of `db_open`, `db_query`, `db_query_rows` and `db_execute`: 11 blocks.
- `json_value_object.rs`, a native `JsonValue`: 8 blocks.
- `db_handle_object.rs`, a native database handle: 8 blocks. It is the twin of `json_value_object.rs`, so it came with it.

In the two object files, `==` and printing read both objects in one noted block instead of two unnoted ones inside an expression. Nothing a program does changes.

Found on the way and fixed: the doc of `is_native_db_tool` said `db_query_rows` is not made natively and `corvid build` refuses it. The function's own match includes it, and a built program runs it. The doc now says what the code does.

## Tested

- `cargo clippy -p corvid-runtime --lib`: no undocumented block in the three files; the only errors are item 802's two, which main has too.
- `cargo test -p corvid-runtime --lib`: 1364 passed.
- Built programs on both engines: `a_built_program_opens_its_own_database` (3), `a_result_holding_a_database_handle_prints_alike` (2), `untyped_json_reads_alike_on_both_engines` (1); the driver's `executing_sqlite_through_driver` (3) and `executing_json_through_driver` (7). All passed.

## Not tested

- Windows and Linux builds; CI runs them.

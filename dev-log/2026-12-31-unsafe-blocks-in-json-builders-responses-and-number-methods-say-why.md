# Unsafe blocks in JSON builders, responses and number methods say why they are sound

Item 30 of the market-readiness list. Three more files in `ffi_bridge/` note every `unsafe` block and deny an undocumented one:

- `json_builder_object.rs`, a native `JsonBuilder`, the twin of the `JsonValue` and handle objects done before it.
- `response_exports.rs`, `response.header(name)` in a built program.
- `number_method_exports.rs`, the number methods and `Float` failures a built program calls into the runtime for.

## Made stronger on the way

`number_method_exports.rs` had eight safe `extern "C"` functions (`corvid_float_arith_failed`, `corvid_float_to_int_failed`, `corvid_range_length`, `corvid_range_out_of_memory`, `corvid_int_abs`, `corvid_int_pow`, `corvid_float_pow`, `corvid_float_sqrt`) and one private helper (`answered`) that read a stop place from an address their caller passed. Calling them with any other number would read memory that is not a place record, yet the compiler let any Rust code call them. Each is now an `unsafe fn` whose `# Safety` section says `place` is 0 or a record code generation wrote, as `refinement_hold.rs` already does. Compiled code calls them by symbol, so nothing it does changes, and no Rust code calls them.

Task codes left in comments (native dispatch N4, library failures LF-3 and LF-3c) are gone.

## Tested

- `cargo clippy -p corvid-runtime --lib`: no undocumented block in the three files; the only errors are item 802's two, which main has too.
- `cargo check --workspace --all-targets`: clean.
- `cargo test -p corvid-runtime --lib`: 1364 passed.
- Built programs: `float_arithmetic_always_stops` (4), `native_connectors` (10, reads headers), `native_number_text` (2), `connector_responses` (4), `builtin_methods_e2e` (25); on both engines, `untyped_json_builds_alike_on_both_engines` (4) and `a_run_time_error_shows_its_place_alike_on_both_engines` (1). All passed.

## Not tested

- Windows and Linux builds; CI runs them.

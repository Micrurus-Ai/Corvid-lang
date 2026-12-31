# Unsafe blocks in rules, stop places and request-text checks say why they are sound

Item 30 of the market-readiness list. Four more files in `ffi_bridge/` note every `unsafe` block and deny an undocumented one:

- `decoded_rules.rs`, a built server holding a decoded value to its calc rules: 6 blocks.
- `text_reads_as_its_type.rs`, whether request text is a value of its type: 3 blocks, plus 1 already noted.
- `stop_place.rs`, where a run-time error is written: 4 blocks, 2 of them in its test.
- `rule_check_exports.rs`, `Type.field.check(value)` in a built program: 4 blocks.

Made stronger on the way: `decoded_rules.rs`'s `refused_among` was an `unsafe fn` with no `# Safety` section; it now says what its caller must promise. Nothing a program does changes.

## Tested

- `cargo clippy -p corvid-runtime --lib --tests`: no undocumented block in the four files; the only errors are item 802's two, which main has too.
- `cargo check --workspace --all-targets`: clean.
- `cargo test -p corvid-runtime --lib`: 1366 passed.
- On both engines or both servers: `a_rule_is_asked_alike_on_both_engines` (1), `a_rule_is_asked_alike_on_both_servers` (5), `a_ruled_parameter_is_refused_alike_on_both_servers` (2), `a_broken_rule_shows_its_place_alike_on_both_engines` (1); and `native_route_calc_rules` (1). All passed.

## Not tested

- Windows and Linux builds; CI runs them.

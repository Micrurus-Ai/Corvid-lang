# Unsafe blocks in rule entries, program arguments, scheduling and process end say why they are sound

Item 30 of the market-readiness list. Seven more files in `ffi_bridge/` deny an undocumented `unsafe` block:

- `rule_entries.rs`, the compiled entries a calc rule runs through: 3 blocks noted.
- `native_scalar.rs`, reading a native value by its type's parser: 1 block noted.
- `entry_argument_exports.rs`, a program's command-line arguments: 5 blocks noted.
- `approval_wait_exports.rs`, a built server's request held for approval: 2 blocks noted.
- `process_end.rs`, `list_sort.rs` and `arm_scheduler.rs`: their blocks were already noted, so they gain only the deny.

## Made stronger on the way

- `rule_entries::admits` calls a compiled rule entry with a value's bits, and the entry reads them as a value of the rule's type. It was a safe function, so any caller could hand it other bits. It is now an `unsafe fn` whose `# Safety` section says `bits` must be a live value of the type the rule is written on, and its three callers, in `decoded_rules.rs` and `rule_check_exports.rs`, say why theirs is.
- `entry_argument_exports.rs`'s `arguments` read a Corvid string in a safe function. It is now an `unsafe fn` that says the string must be live.
- `corvid_route_hold_argument`'s `# Safety` section did not say `value` must be live; it does now.

Nothing a program does changes.

## Tested

- `cargo clippy -p corvid-runtime --lib --tests`: no undocumented block in the seven files; the only errors are item 802's two, which main has too.
- `cargo check --workspace --all-targets`: clean.
- `cargo test -p corvid-runtime --lib`: 1366 passed.
- `a_programs_arguments_are_read_alike_on_both_engines` (1), `a_rule_is_asked_alike_on_both_servers` (5), `native_route_calc_rules` (1), `serve_held_requests` (4), `a_route_and_an_approval_refuse_alike` (2), `builtin_methods_e2e` (25). All passed.

## Not tested

- Windows and Linux builds; CI runs them.

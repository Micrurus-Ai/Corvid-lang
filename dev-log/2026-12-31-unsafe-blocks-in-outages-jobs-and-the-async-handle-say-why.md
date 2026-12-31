# Unsafe blocks in outages, job runners and runtime setup say why they are sound

Item 30 of the market-readiness list. Three more files in `ffi_bridge/` note every `unsafe` block and deny an undocumented one:

- `outage.rs`, how a built program holds or stops on a failure: 6 blocks.
- `job_runner_exports.rs`, the calls a compiled job runner makes: 4 blocks, plus 2 already noted.
- `tokio_handle.rs`, the runtime's setup and the declarations a built program registers before it: 5 blocks.

## Made stronger on the way

Three safe `extern "C"` functions in `outage.rs` (`corvid_list_bounds_error`, `corvid_library_arithmetic_failed`, `corvid_runtime_fail`) read a stop place from an address their caller passed, so any Rust code could hand them a bad one. Each is now an `unsafe fn` whose `# Safety` section says `place` is 0 or a record code generation wrote, as the number methods' exports became in the slice before. Compiled code calls them by symbol and is unchanged; no Rust code calls them.

Task codes in the comments touched here (LF-3, LF-3c, ND-2, WT-3, N1) are gone. Others remain elsewhere in these files' comments.

## Tested

- `cargo clippy -p corvid-runtime --lib`: no undocumented block in the three files; the only errors are item 802's two, which main has too.
- `cargo check --workspace --all-targets`: clean.
- `cargo test -p corvid-runtime --lib`: 1365 passed.
- `native_run_time_errors` (4), `native_job_runner` (3), `a_missing_key_in_a_map_compound` (1), `constant_arithmetic` (4), `hardening_e2e` (6), `native_try_else` (5), and the runtime's `cdylib_catalog` (35), which builds a library and holds its arithmetic failures for the host. All passed.

## Not tested

- Windows and Linux builds; CI runs them.

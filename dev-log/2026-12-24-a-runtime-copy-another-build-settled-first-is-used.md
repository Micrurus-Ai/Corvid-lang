# A runtime copy another build settled first is used

Found by the interop session on Windows: `cargo test -p corvid-abi --test build_integration` failed once in two of its three tests with "settle the copy of `target\debug\corvid_native_runtime.lib`: Access is denied. (os error 5)". Run again with nothing changed, all three passed.

## Cause

Each native build links a settled copy of the runtime archive, named for the runtime it holds, and written by a rename so it is whole the moment it exists (`runtime_staticlib::settled_copy`). Two builds of the same runtime settle the same name. When both settle at once, Windows refuses the second rename because the first build already has the file open, and the build failed, although the copy it wanted was there and whole.

## Change

When the rename fails, `settled_by_another` checks the copy that is already there. If that copy holds this runtime, it is the same archive and it is used. Otherwise the failure stands, with its message as before. A rename that worked is unchanged.

## Tested

- Two unit tests in `runtime_staticlib`: a failed rename next to a good copy uses it; a failed rename with no copy, or a copy of another runtime, fails.
- `corvid-abi`'s `build_integration` (3) and `corvid-driver`'s `native_run_time_errors` pass on macOS, and `cargo check --workspace --all-targets` is clean.

## Not tested

- The race itself on Windows. It needs two builds to rename onto one file within the same instant, and no session here can make that happen on demand. The proof is that the Windows jobs stop failing this way.

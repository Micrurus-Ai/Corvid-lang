# Cargo without a toolchain is named as such

Readiness 1183, from the testers' third round. Three testers whose home folder had been moved were told that cargo "is not installed here" by `corvid build --target server`, and "Rust not installed" by `corvid doctor`, while `cargo` was on their `PATH`. It was rustup's cargo, which runs and fails when no toolchain is chosen for the home folder.

## What changed

- The check that a server build can run now tells apart a cargo that cannot be started, which is not installed, from one that starts and fails (`ServerToolchainMissing`). The second is refused with its own sentence, which says cargo is installed but did not run, gives `rustup default stable`, and ends with the first line cargo said.
- `corvid doctor` reads the same check, so it says the same.
- The command reference and the book's chapter on building say so.

## Tested

On macOS: two new driver tests, one with a stand-in cargo that prints rustup's error and exits 1, and one with no cargo. `corvid doctor` with that stand-in as `CARGO` said "Rust not installed" before and says "Rust is installed but cargo did not run" with rustup's line now. Doctor's tests pass, and the workspace compiles with all its targets.

## Not tested

A real rustup with no default toolchain, and Windows, where the stand-in is a shell script and the test does not run.

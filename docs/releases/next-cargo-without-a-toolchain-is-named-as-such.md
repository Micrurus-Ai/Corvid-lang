# Cargo that does not run is not called missing

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**`corvid build --target server` and `corvid doctor` no longer say Rust is not installed when cargo is there but does not run.** A rustup cargo with no toolchain chosen for the home folder, as after a home folder is moved, was called missing. Both now say cargo is installed but did not run, with what cargo said, and that `rustup default stable` chooses a toolchain.

**Who is affected:** anyone whose rustup has no default toolchain for their home folder.

**What to do:** run `rustup default stable`, then build again.

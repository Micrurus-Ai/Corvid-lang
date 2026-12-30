# Cargo that does not run is not called missing

When `cargo` is on your `PATH` but does not run, as rustup's does when no toolchain is chosen for your home folder, `corvid build --target server` and `corvid doctor` now say that cargo is installed but did not run, and pass on what it said. Before, both said Rust was not installed. With rustup, `rustup default stable` chooses a toolchain.

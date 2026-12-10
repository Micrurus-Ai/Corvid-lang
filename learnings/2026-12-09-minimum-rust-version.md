# 2026-12-09: building Corvid from source needs Rust 1.89

The workspace's declared minimum Rust went from 1.98 to 1.89, the oldest version its dependencies allow. If your system's Rust is 1.89 or newer, `cargo build` works without updating it.

Released binaries are built with a newer compiler than the minimum; that did not change.

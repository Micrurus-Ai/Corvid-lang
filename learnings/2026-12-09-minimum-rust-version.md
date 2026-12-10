# 2026-12-09: building Corvid from source needs Rust 1.92

The workspace's declared minimum Rust went from 1.98 to 1.92, the oldest version the released feature set's dependencies allow. If your system's Rust is 1.92 or newer, `cargo build` works without updating it.

Released binaries are built with a newer compiler than the minimum; that did not change.

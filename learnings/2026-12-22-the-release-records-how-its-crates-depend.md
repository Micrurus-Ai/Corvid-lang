# A release's inventory says which Rust crate depends on which

Each Corvid archive now carries `lib/corvid-rust-dependencies.json` beside `lib/corvid-rust-notices.txt`. It lists the same Rust crates, with the crates each one depends on. The inventory each release publishes (`corvid-<target>.<ext>.cdx.json`) now has those relationships in its CycloneDX `dependencies`, so a scanner can show the path that brings a crate in. A release whose two files list different crates, or whose graph names a crate it does not list, is stopped before it is published.

### The workspace check in its own job, and a pilot cache of compiled dependencies

Issue #931 measured where a pull request's five-hour wait goes. Two parts of it are CI's own work, and the owner asked for both on 2026-12-18.

**The check in its own job.** `cargo check --locked --workspace --all-targets` ran inside the `cli` shard, the longest, and added its own length to it. It now runs as its own job, `cargo check --workspace`. The required `cargo test --workspace` result waits for it, and fails when it fails, so the required check keeps its name and still covers the check.

**A pilot of caching compiled dependencies.** Each shard spent about 10 of its 23 minutes compiling the same dependencies from scratch, because only downloaded crates were cached. Each shard and the check now restore a cache of compiled dependencies (`Swatinem/rust-cache`, pinned to v2.9.3's commit), one per shard, keyed by the lockfile and the toolchain.
- It is saved only from `main`, so a pull request or the queue restores and never writes. The repository already holds about 12.7 GiB of caches, and writes from every branch would evict each other.
- The workspace's own crates are never cached (`cache-workspace-crates: false`), so every build script of ours runs fresh. That includes the runtime archive's source stamp, so its check is unchanged.
- The cache replaces the shards' cache of downloaded crates, which `rust-cache` keeps too.

**Measured.** Not yet. The first run on `main` saves the caches, and the runs after it restore them. The measure is net minutes per shard: compile time saved against the time spent restoring. Desktop posts the before and after numbers on #931. If a shard does not gain, its cache comes out.

**Tested.** `scripts/test_launch_check.py` (38 tests, which read `ci.yml`). The workflow parses as YAML. Nothing else can test a workflow before it runs; this pull request's own run is the first proof that the check job and the shards work. Its caches restore nothing, since `main` has not saved them yet.

### The workspace tests run on three runners

**Why.** Every pull request waited about 45 minutes, most of it on one job: `cargo test --workspace` took 39 minutes, and every later job waits for it. A stack of pull requests landed one every 45 minutes however small each was.

**What the time was.** One run's log: 5 minutes compiling, 28 minutes running 382 test binaries one after another. Three packages hold most of it: `corvid-cli` (about 10 minutes), `corvid-host-compliance-tests` (5) and `corvid-codegen-cl` (4).

**What changed.** The job is a matrix of three shards: `cli`, `native` (the host compliance tests and the code generator) and `rest` (every other package, with `cargo check --workspace`). Each is about nine or ten minutes of tests. A final job keeps the name `cargo test --workspace` and passes only when every shard passed, so the branch protection rule and the jobs that wait on it are unchanged.

**Decisions.**

- **Shards by package, not cargo-nextest.** nextest would run binaries in parallel on one runner, but a hosted runner has four cores and many of these tests build native binaries; more runners is the larger gain and changes nothing about how a test runs.
- **`rest` excludes rather than lists.** A new crate is tested without anyone remembering to add it to a shard.
- **The aggregate job fails on anything but success,** so a cancelled or skipped shard cannot pass the gate.

**Cost.** Three runners for about 17 minutes each instead of one for 39: more runner minutes in total, free on a public repository.

**Measured.** The first green run of the split: `cli` 12.5 minutes, `native` 17, `rest` 26, so the gate fell from 39 minutes to 26. `rest` was the slow one, so the ABI and differential verifier tests (about four minutes) and the whole-workspace check (two) moved to `cli`. The first run of all failed: the `cli` shard asked for `--lib` and `corvid-cli` has no library; it now asks for `--tests`, which covers the same targets.

**Not checked locally.** A workflow can only be proven by running it; this pull request's own run is the test. One risk to watch there: a package built alone can resolve features differently from the whole workspace.

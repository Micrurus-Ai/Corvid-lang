# The Windows command-line tests run on four runners

**What was weak.** The nightly Windows run of every `corvid-cli` test ran on one runner. It grew from 1 h 42 min to over 3 h in two days, as each new test that compares the two servers builds a server of its own. A run was cancelled at its 180-minute limit while still passing tests, and the limit was raised to 300 minutes, which only bought time (readiness item 292).

**The change.**
- `scripts/test_shard.py` reads the crate's test targets from `cargo metadata` and splits them across N shards.
- The 68 targets that build a program are dealt out first, one to each shard in turn, then the rest. A target counts as one when its source builds a server or runs `corvid build`.
- Shard 0 also runs the unit tests (`--bins`, plus `--lib` for a crate that has a library).
- `--check N` fails unless every target is in exactly one shard. Because the list comes from `cargo metadata`, a new test needs no list kept by hand.
- `windows-command-line.yml` runs four shards on their own runners, each under a 180-minute limit. Each writes its time to the run's summary, so growth is seen before it stops a run.

**Alternatives.**
- Sharing built servers between tests is the other half of item 292, and is not done. It changes many tests, and sharding gives the time back now.
- `cargo nextest`'s partitioning splits by test, not target, but each runner still builds every target. It also adds a tool to the toolchain. Splitting by target builds only that shard's test binaries.

**Tested.**
- `python3 scripts/test_shard.py corvid-cli --check 4`: 213 targets in shards of 54, 53, 53 and 53.
- `cargo test --no-run` with shard 3's arguments builds its targets.
- `--lib` is left out for `corvid-cli`, which has no library (cargo refuses it), and kept for `corvid-driver`.
- The workflow file parses as YAML.

**Not tested here.** The Windows run itself. It was started on request from this branch, and its result is recorded on the pull request.

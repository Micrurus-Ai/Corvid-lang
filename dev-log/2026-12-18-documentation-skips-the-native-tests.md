### A change to documentation alone skips the native tests, and the slowest shard is split

Market readiness, item 195. This was found by a tester. The 2026-12-16 entry had left two things to do.

**The native shard.** For a change to documentation alone, the workspace tests' `native` shard now skips its steps and passes at once. It reads no documentation and took about 20 minutes. A leg of a matrix cannot be skipped by itself. The check main requires is `cargo test --workspace`, the shards' one result, not the shards. So no twin job is needed: the leg stays and does nothing. The shards now wait on `changes` (`changed-code.yml`), which takes seconds. The `cli`, `built-programs` and `rest` shards still run for documentation, because they compile the examples in every page and hold the generated references.

**The slowest shard.** On main on 2026-12-17, `cli` took 30 to 46 minutes, against about 20 for `native` and `rest`. Its log showed 35 minutes of test binaries, 13.5 of them in `native_routes` and 3 in `build_server`. Those two files, which build and run a program for most of their tests, moved to a fourth shard, `built-programs`, of about 16.5 minutes of tests. That leaves `cli` with about 18.5.

**One place says what each shard runs:** `.github/scripts/workspace-test-shard.sh`.
- The `cli` shard's file list comes from what is on disk, so a new `corvid-cli` test file lands in `cli` without an edit.
- The script refuses by name if a file it lists as a built-program test is renamed or removed. Otherwise that file's tests would quietly stop running.
- `cli` runs two `cargo test` commands and fails if either fails.

**Tested.**
- The script was run with a stand-in `cargo` that prints its arguments, for each shard. The cli and built-programs file lists together hold all 157 `corvid-cli` test files, once each.
- An unknown shard and a missing listed file each refuse with exit 2.
- A failing first command in `cli` fails the shard.
- The workflow parses as YAML, and every heavy step of the shard carries the skip condition.

**Not tested here:** the workflow itself on GitHub. This pull request's own run is the first. Its four shard times, and a documentation-only pull request's native leg, are the check. actionlint is not installed on this machine.

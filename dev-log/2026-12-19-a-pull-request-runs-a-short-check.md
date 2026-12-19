# A pull request runs a short check; the merge queue runs the whole suite

The owner approved this change on 2026-12-19, through Desktop. It is to merge only after `v0.2.6-beta.2` is tagged.

Measured over the last 25 successful `ci` runs:
- a pull request's run took 41 to 53 minutes (median about 47);
- the merge queue then ran the same suite again, 36 to 58 minutes (median about 46).

So each change waited about 93 minutes, and a fix stacked on a fix about three hours. The queue already tests each entry on top of the latest main, so running the suite twice proved nothing new.

## What changes

`changed-code.yml` answers two more things:
- `full_suite`: `false` on a pull request that changes code without the `full-ci` label, which then runs the short check;
- `touched`: the crate directories the pull request changes.

The short check is:
- `cargo check --workspace --all-targets`, as before;
- the documentation and effect-system gates and the other jobs a pull request already ran, as before;
- in the `rest` leg of the workspace tests, the library and binary tests of each touched crate, and the documentation drift gate (`workspace-test-shard.sh short`). The other three legs pass at once, as the native leg already does for documentation alone.

The job names do not change, so the checks main requires report on both events.

These still run the whole suite:
- the merge queue and a push to main;
- a pull request that changes CI itself (`.github/`), the workspace's manifest or lockfile, `.cargo/` or the toolchain;
- a pull request that changes documentation alone, which keeps the run it had, because the shards compile every page's examples;
- a pull request labelled `full-ci`. The label takes effect on the next push, because a label does not start a run, so labelling never cancels the run a pull request has.

## What a pull request no longer proves

Its run no longer runs:
- the integration tests (`tests/*.rs`), including the tests that build and run a program on both servers;
- the tests of crates it does not touch but that depend on what it touched;
- the native shard (`corvid-codegen-cl`, `corvid-host-compliance-tests`), unless it touches those crates, and then only their library tests.

All of these run in the merge queue. A failure there takes the entry out of the queue, and the entries behind it are rebuilt.

That is the trade: a failure only the whole suite catches now shows in the queue, not on the pull request. Departures from the queue are to be measured over the next 50 merges on #931. If they cost more than the hour saved, the short check grows: the touched crates' integration tests first.

## AGENTS.md

Rule 22 says to "let the pull request's own checks pass first". That stays true: they are now the short check. Proposed sentence for the owner, passed on by Desktop: "Let the pull request's own checks pass first: a short check of what it touches, since the merge queue runs the whole suite. Label a risky change `full-ci` to run the whole suite on the pull request."

Tested:
- `workspace-test-shard.sh short` locally with `TOUCHED_PACKAGES="corvid-ir nonexistent"`: corvid-ir's library tests and the drift gate ran, and the directory that is not a crate was passed over (54 seconds, warm).
- Both workflow files parse as YAML.

Not tested:
- the workflow on GitHub. This pull request changes `.github/`, so it runs the whole suite itself. The short check is first seen on the next pull request after it merges.
- `actionlint`, which is not installed here.

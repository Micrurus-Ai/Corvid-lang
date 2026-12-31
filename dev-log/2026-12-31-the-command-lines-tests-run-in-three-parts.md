# The command line's tests run in three parts

Every pull request waited for one job, `workspace tests (cli)`. On 2026-12-31 it took 105 minutes, 93 of them running `corvid-cli`'s test files one after another; the next slowest took 45.

## Decisions

- **Three parts, dealt by `scripts/test_shard.py`,** which already splits the same tests for Windows. It reads the files from cargo, so a new one has a part with nothing to list by hand.
- **The `built-programs` part is gone,** with its list of two files. The splitter deals out the files that build a program first, so the list has no use.
- **Three, not four.** By that run's timings, three take 30 to 33 minutes of tests each. `rest`, at 45 minutes, then decides the wait, so a fourth would use a runner and save nothing.
- **One cache of compiled dependencies for the three.** They compile the same ones.

## Found on the way

`scripts/test_merge_queue_checks.py` called its test runner in the middle, so the checks written after that line had never run in CI. They run now, and pass. No other script in `scripts/` does this.

## Tested

The split was worked out from one run's timings, matched to the files by their order. With a stand-in for cargo, each part is given its files (126, 125 and 125 of 376), a part that does not exist fails by name, and a failing test fails its part. `test_merge_queue_checks.py` passes, 9 tests, and fails when the matrix lacks a part.

## Not tested

The parts on GitHub's runners, before the pull request's own run, and so how long they really take.

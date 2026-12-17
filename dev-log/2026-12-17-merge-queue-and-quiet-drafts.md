# Pull requests merge through a queue, and drafts wait quietly

**Date:** 2026-12-17

## Why

On 2026-12-17, 65 workflow runs were queued with 3 running. The repository
is public on GitHub's free organisation plan, so every session shares about
20 Linux and 5 macOS runners. Each pull request ran its full checks, then
its merge ran main's full checks again, and a merge of main into a waiting
branch restarted its run. The limit was the runners, not the time a job
takes.

## What changed

- `ci`, `app-deploy-smoke`, `demo-verify` and `reproducible-build` (the
  workflows that hold main's required checks) run on `merge_group`. With the
  merge queue on, the pull requests that are ready are tested together on
  top of main in one run and merge together. Nothing is skipped: the queue
  runs every required check, on the code that will be on main.
- `changed-code.yml` answers `code=false` for a draft pull request, so a
  draft skips the code jobs. A draft cannot merge, so this skips no gate.
  The four workflows also run on `ready_for_review`, so marking a draft
  ready runs everything in full.

- The dependency advisories (three jobs: `cargo audit`, `osv-scanner`, `npm
  audit`) run on a pull request only when it changes a file they read:
  `Cargo.lock`, a `Cargo.toml`, an npm `package-lock.json` or `package.json`,
  `.cargo/audit.toml`, `osv-scanner.toml`, or their own workflow. They still
  run daily, so a new advisory against an unchanged lockfile is found.
  `changed-code.yml` answers this as `dependencies`.

The owner asked for all three, for the queue to be switched on for `main`
once this is on main, and, since CI was slow to hand out runners, for this
pull request to be merged by hand without waiting for its own checks: a
one-off exception, for a change to workflow files only.

## Working practice that goes with it

- Merge main into a waiting branch only when it conflicts. Main is not
  required to be up to date, and each merge restarted a full run.
- A pull request stacked on another carries both. Land the top one, and
  close the one beneath it, without running both.

## Tested

- The five files parse as YAML with the expected triggers.
- None of the four workflows reads a field only a pull request has; the
  `cancel-in-progress` condition is false for a queue run, which is right,
  since each queue run has its own ref.
- `scripts/test_playground_publishing.py`, the one test that reads
  workflow text, passes.
- The decision step, run locally with a stand-in for `gh`: a code change
  answers `code=true dependencies=false`, a change with `Cargo.lock`
  `code=true dependencies=true`, a page alone `code=false dependencies=false`.

## Not tested

- A run on `merge_group` itself: that happens only once the queue is on.
  The first queued pull request is the test, and if its checks do not
  start, the queue is switched off again.

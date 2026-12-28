# A lost lease stops a Windows job runner and what it started

Readiness 718, the Windows half of 714. Proposal: `docs/proposals/a-lost-lease-stops-a-windows-job-runner-and-what-it-started.md`.

## What changed

- New `crates/corvid-cli/src/job_object.rs`, Windows only:
  - `HeldJob::hold` puts a runner, started with `CREATE_SUSPENDED`, in a job of its own, then resumes its thread.
  - `HeldJob::stop` stops every process in the job.
- `native_jobs::output_until` starts the runner suspended on Windows and holds it in a job. On a lost lease it stops the job, as Unix kills the process group. A runner that cannot be held is not run.
- `corvid-cli` depends on `windows-sys` 0.61 on Windows, the version the runtime already uses, with four features. No new crate enters the lock file.
- CI's Windows job runs `cargo test -p corvid-cli --bin corvid native_jobs`.

## Decisions

- Suspend, then assign, then resume, so nothing the runner starts can begin outside the job. Assigning after an unsuspended start would rest on timing.
- Stop the job only on a lost lease, not when it closes, as on Unix.
- The full reasoning is in the proposal.

## Tested

- On this Mac:
  - `cargo test -p corvid-cli --bin corvid native_jobs`: the two Unix tests, unchanged.
  - `cargo check -p corvid-cli`.
  - The new module, and the Windows test's helper, type-checked for `x86_64-pc-windows-msvc` in a scratch crate with only `tokio` and `windows-sys`. The whole command line cannot be checked for Windows here, because its C dependencies need the Windows compiler.
- Not run here: the two Windows tests. CI's Windows job runs them on this pull request, and they are the proof. They are the twin of the Unix lost-lease test, and a test that a suspended runner still runs to its end with its output and exit code.

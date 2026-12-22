# The command line's tests run on Windows

Windows is a platform the release ships, but CI runs only the installer and a handful of runtime tests there. No job runs `corvid-cli`'s tests, which start servers, build programs, pipe output and walk paths: exactly where Windows behaves differently.

## What a first run found

A one-off run of every `corvid-cli` test on `windows-latest` (2026-12-22, a branch never merged) gave 1217 passed and 8 failed, in about two hours and thirteen minutes, most of it compiling:

- a built server's start-up check and readiness probes left their traces, because Windows does not delete a file still open (fixed separately: the tracer closes its file first);
- `install_guide` split the book on `\n`, and the Windows checkout gives `\r\n` (fixed here);
- five Python tests had no `corvid_python` plugin, because the run did not build it (built here);
- `what_a_request_says_reaches_the_servers_log` logged four of six export failures under `corvid serve` (reported to the session that owns serve).

## The design

A workflow of its own, `windows-command-line.yml`, runs `cargo test -p corvid-cli --no-fail-fast` on `windows-latest` after building the native runtime and the Python plugin. It runs nightly and on request.

## Alternatives

- **On every push to main, in ci.yml's Windows job.** Two hours of a Windows runner per push, on days with a dozen pushes, crowds out the runners the rest of CI needs. Rejected for now; the focused Windows checks stay on every push.
- **A chosen subset on every push.** Which tests touch the operating system is not something a list keeps true: a test that starts a process today may be added under any name tomorrow. A subset would quietly stop covering what it was chosen for. Rejected.
- **Nightly, the whole suite.** Finds a Windows difference within a day of the change that caused it, at one run's cost a day. Chosen.

## Across the tiers

Nothing a program can do changes; this is how the project checks that the command line, which serves the interface, runs the backend and calls models, behaves the same on the third platform it ships for.

## Out of scope

Running the suite on Windows on Arm (the release builds it; no Arm Windows runner is used yet), and moving any of it onto every push.

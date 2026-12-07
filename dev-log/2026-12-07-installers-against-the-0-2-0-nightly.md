### The installers, against the first 0.2.0 nightly

**Why.** The one part of the first hour nobody had been able to test was the install itself: the installer scripts fetch only a published release, and none had been published since 2026-11-30. Today's scheduled release run passed on all six platforms and published `nightly-2026-12-07-dbed2d1`, the first build that calls itself `0.2.0`. It was also the first real run of the job that reports a failed nightly; it passed and opened nothing.

**What was run.** The README's install commands with `CORVID_VERSION=nightly`: in a fresh `ubuntu:24.04` container, and on Windows into an empty `CORVID_HOME` with the profile and editor steps off. Then the first-hour steps. Recorded as run 7 in the [audit results](../docs/proposals/first-hour-audit-results.md).

**Result.** Both installs work and both report `corvid 0.2.0`. Linux takes 31 seconds from the command to a working `corvid` in a new shell. Every step after the install works on both, and on Linux with a compiler added the starter builds and runs natively.

**Found, and filed rather than fixed.** Neither stops a newcomer.

- The Windows download prints one line and then nothing. The archive is 228 MB; on the slow link here it took nine minutes.
- With a C compiler present, the first `corvid run` is silent for about ten seconds while it links.

**Audit state.** The Windows and Linux runs (FH-1, FH-2) are done except the editor step. macOS has only the release build's own install-and-run check, on both macOS targets, while the Mac session is off.

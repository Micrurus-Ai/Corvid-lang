# First-hour friction audit (B23, launch track step 2)

**Status:** plan, 2026-11-28. A process, not a feature: no grammar, no review.
**Owner:** Windows session for Windows and Linux; the Mac session for macOS.
**Roadmap:** [launch track](../backend-ai-roadmap.md#v020-the-launch-launch-track-decided-by-the-owner-2026-11-28) step 2.

## Why

A developer who hits a stumble in their first hour usually leaves and does not come back. Each stumble below is either fixed before launch or filed with a date. The audit is repeated until a run on each OS has none, and again after B24 adds the flagship demo.

## The run

Run each step on a machine, or a fresh user account, that has never had Corvid. Write down every place the person would stop: an error, a missing step, a wait with no output, a message that does not say what to do, or a doc that does not match what happened. Time each step.

1. **Find and install.** From the README alone: the install command for this OS, run as written. The `corvid` command works in a new terminal. `corvid doctor` passes, or says exactly what is missing.
2. **First project.** `corvid new notes && cd notes && corvid run`. It prints the greeting and the AI step's summary with no account or key (B21). It takes less than a minute after install.
3. **Change it.** Edit the notes. The refusal names the command to record a new answer. With a provider key set, `corvid run --live --record` works, and the next offline run uses the new answer.
4. **Editor.** Open the project in VS Code with the Corvid extension: highlighting works, an error shows on save, and go to definition works.
5. **A served app.** `corvid new site --web && cd site && corvid serve`. The page opens in a browser. An edit shows on reload.
6. **The tour.** `corvid tour --list`, then three topics. Each runs as described.
7. **Something wrong on purpose.** A type error, a missing `traces:` in a served program, and a `@budget` exceeded. Each error names the problem and the fix in plain words.
8. **Ship (once B43 lands).** `corvid ship --plan` prints a plan the person understands.

## What is recorded

For each stumble: the OS, the step, what the person saw, what they had to know that nothing told them, and the fix. The fix is one of:

- a change to the error message or the doc;
- a change to the tool;
- a filed task, with a reason it cannot wait.

The results go in `docs/proposals/first-hour-audit-results.md`, one section per run.

## Slices

- [x] FH-1. Windows: done 2026-12-07, in two parts. Run 6 walked the steps on the release candidate archive, and run 7 used the real installer against the first `0.2.0` nightly, into an empty `CORVID_HOME` on a machine with no C compiler. Not covered: a fresh user account as such, and the editor step, which needs a desktop session.
- [x] FH-2. Linux (Ubuntu): done 2026-12-07 in fresh `ubuntu:24.04` containers (runs 5 to 7): the README's install command against the `0.2.0` nightly, then every step but the editor. What it found is fixed or filed in the results.
- [x] FH-3. macOS: a run by the Mac session on a fresh account, then fix what it found. Run 3, 2026-11-29: eight stumbles, four fixed, four filed or passed to their owners ([results](first-hour-audit-results.md#run-3-macos-simulated-clean-environment-against-nightly-2026-11-29-9d7d4ec)).
- [ ] FH-4. A second run on each OS after the fixes, then again after B24.

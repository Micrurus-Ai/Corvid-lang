### A failed nightly opens an issue

**Why.** The scheduled release build failed for six days in December 2026 before anyone looked ([a week of failed release builds](2026-12-06-release-build-broken-for-a-week.md)). It gates no pull request, and a failed scheduled run notifies nobody who is working in the repository.

**What changed.** The release workflow ends with a `report` job that runs only for the schedule. A failed run opens one issue, "The nightly release build is failing", naming the commit, the run, how to read its failed jobs and how to try a fix on all six platforms without publishing. Each later failure comments on the same issue. The next run that publishes a nightly closes it.

**Two cases decided.**

- A day `main` has not moved builds and publishes nothing. That is neither a failure nor proof the build works, so it neither opens nor closes the issue: closing follows a published nightly, not the absence of a failure.
- A manual or tag run is not reported. Whoever started it is watching it, and a trial run on a branch that fails must not open an issue about `main`.

**Proof.** The step's script was run here against a stand-in `gh` in the five cases: first failure (creates), a later failure (comments), a pass with the issue open (closes), a pass with none open (does nothing), and a quiet day with the issue open (does nothing). The job itself first runs at the next schedule; it is not proven on GitHub until then.

**Release build state.** After the four fixes, two unpublished runs passed between them on all six platforms.

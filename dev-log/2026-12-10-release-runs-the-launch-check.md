### A stable or beta release is not published unless the launch check passes

**Why.** The owner decided on 2026-12-10 that a failing launch-check gate stops a release (market readiness item 42; `docs/proposals/launch-check.md`, slice 5).

**What changed.** The release workflow has a `launch-check` job. It runs the check's own unit tests and then `python3 scripts/launch_check.py`. The `publish` job needs it: a stable or beta tag is published only when the archives were built and hashed and every gate passed.

**What this means today.** Four gates do not pass: the reference's examples outside the snippet test (in progress), and three gates that are not built (the README's first example run with no credentials, evidence for the front page's claims, the playground). So a version tag pushed today builds every archive and publishes nothing. That is the decision working as intended. To release before a gate can pass, the gate is removed in `scripts/launch_check.py` with the reason beside it, in a change a reviewer sees.

**Decisions.**
- *Nightlies are not held to it.* A nightly is built from `main` every day, in public, and is marked a prerelease. Holding it to the launch check would stop nightlies today and until the last gate is built. The owner's decision was about a release; this reads that as a versioned one. If nightlies should be held too, it is one line: drop the `channel != 'nightly'` condition.
- *A separate job, beside the builds.* It adds no time to a release: it runs while the six platforms build.
- *The publish condition names each result.* A skipped job skips its dependents by default, and the check is skipped for a nightly, so `publish` states that it runs when the check passed or was skipped, and only when the archives were hashed.

**Proof.** The workflow file parses, and its jobs, `needs` and conditions read back as intended.

**Not tested.** The workflow has not run. It runs on a version tag, the daily schedule or a manual dispatch, and none was triggered: a tag is the owner's to push, and a manual run with a nightly channel skips the new job. The first real test is the next scheduled nightly (the job must be skipped and the nightly still published) and the next version tag (the job must run and, today, stop the publish).

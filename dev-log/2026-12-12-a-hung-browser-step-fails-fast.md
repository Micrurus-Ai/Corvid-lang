### A hung browser step fails fast, and by name

**Why.** The playground's browser test, added to CI in #540, did not exit on the runner's default Node. The step "Use the playground in the browser" stayed in progress until GitHub's six-hour limit. The job is not required for merging, so pull requests merged around it, and I read its "pending" on merged pull requests as left over. It was a hang, on every run from #540 until #546 pinned Node 20 in that job for another reason. On `main` one hung run held the workflow's queue: every later run on `main` was cancelled or left waiting behind it, so `main` had no finished CI run for six hours.

**What changed.**
- *The pull-request job has a limit*: thirty minutes for the job and ten for the browser step. It takes about three minutes when it works.
- *The release's launch-check job uses Node 20*, as the pull-request job does. Without this the release gate would have run the same test on the runner's default Node and sat until that job's sixty-minute limit.
- *The launch check stops a step that hangs.* Each step of the playground gate may take twenty minutes; one that does not finish is stopped and the gate fails, naming the step and saying it did not finish.
- *A test holds the two jobs together*: both pin Node 20 and both have a limit.

**What is not known.** Why the test does not exit on the runner's default Node. It exits on Node 18, 20 and 22 here. The test's Playwright is 1.45.3, the version the older browser demo pins beside Node 20, which suggests the demo met the same thing. Filed as market readiness item 122: move both browser tests to a current Playwright and drop the Node pin, with the default Node in CI to prove it.

**Decisions.**
- *A limit on every job that drives a browser.* A browser that does not exit is the most likely way for a job to hang, and a hang on `main` stops everything behind it.
- *The gate fails; it does not retry.* A hang at release time is a reason to stop and look.
- *Three tiers.* CI and release plumbing; nothing to offer an assistant.

**Tested.** The launch check's own tests pass (24, two new): a step that hangs is stopped and fails the gate by name, and the two jobs pin the same Node and have limits. The pull-request job has finished in about three minutes on the two pull requests since Node 20 was pinned.

**Not tested.** The job limit itself has not fired. The release job's new steps still first run at the next tagged release.

**Slips of mine.** I added a browser test to CI without watching its first run finish on the runner. I then saw the job "pending" on four merged pull requests and reported it as stale each time. My own note says to open any check that is not finished or cancelled; I did not.

**Left for the owner.** Six runs were still hung when this was written (one on `main`, five on merged pull requests). Each ends at its six-hour limit. Cancelling a run was declined earlier in this session, so they were left to run out.

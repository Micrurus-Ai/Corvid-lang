### The launch check holds the playground

**Why.** The launch check's playground gate was waived for 0.2.2 because there was no playground. There is one now, and CI builds and uses it on every pull request. A release must be held to the same thing: a waiver left in place after its reason is gone is a gate nobody is holding.

**What changed.**
- *A real gate* in `scripts/launch_check.py`, "the playground is built, and answers when it is used in a browser". It builds the playground from the checkout, checks every example through the bindings a browser loads, checks what the page shows for each, then opens the page in a headless browser, types in it and presses its buttons. The first step that fails stops the gate and is named with the end of its output.
- *The waiver is gone*, and a test fails if any gate in the release's list is waived again without that test being changed where a reviewer sees it.
- *The release workflow* installs what the gate needs: the `wasm32` target, the bindings tool at the version the lock file pins, and a headless browser.

**Decisions.**
- *The same four steps as the pull-request job, held together by a test.* The gate lists its steps once (`playground_steps`); a test reads `ci.yml` and fails if CI stops running any of them. The two cannot drift apart silently.
- *A missing tool fails the gate by name* (`node` is not installed), never as a skipped step.
- *Three tiers.* No language surface here; this is the release being held to what the front page shows.

**Tested.** The launch check's own tests (22) pass, six of them new: the steps run in order and the browser is told where the built playground is; a failing step stops the gate and is named; a missing tool fails it; a skipped gate is not a pass; the gate and CI run the same steps; no gate is waived. `launch_check.py --skip-tests` prints the new gate as not passing.

**Not tested.** The gate has not been run for real from end to end: this machine builds in WSL, which has no Node, and has Node on Windows, which has no Rust toolchain that links. Each of its four steps has run on its own, here or in CI. The release workflow's new steps run only when a release is prepared; an unpublished manual run of that workflow after this merges will show them.

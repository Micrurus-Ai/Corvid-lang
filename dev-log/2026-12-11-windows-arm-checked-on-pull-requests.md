### Pull requests are checked for Windows on Arm

**Why.** Windows on Arm is a platform the release ships, and only the release workflow built it. A module that needs the coroutine library was added without the condition that leaves it out there, and two nightlies failed before anyone read the runs (fixed in the entry before this one).

**What changed.** The Windows job in pull-request CI adds the `aarch64-pc-windows-msvc` target and runs `cargo check` for the runtime library and the command line. A check compiles without linking, so it runs on the ordinary Windows machine.

**Decisions.**
- *A step in the existing Windows job, not a new job.* One more required check would have to be added to the branch rules; the job that already guards Windows-only behaviour is where a reader looks.
- *The runtime and the command line, with default features.* That is everything the release builds for the target except the model features, which the release turns on. Narrowing named below.

**Proof.** The check's first run is on this change's own pull request, which sits on the fix. That the same compile fails without the fix is shown by the two failed nightlies, not by a run of this step.

**Not tested, and still narrow.**
- The model features (`local-models`, `onnxruntime`) are not checked for the target; the release builds with them. Widening is filed with the list's item on this check.
- A check does not link, so a link failure on Windows Arm is still found only by the release workflow.

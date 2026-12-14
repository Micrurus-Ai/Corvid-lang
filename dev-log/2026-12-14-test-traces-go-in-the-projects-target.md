### Test traces go in the project's target

**Why.** The second AI tester (2026-12-13) found `run-*.jsonl` files under `src/target/trace/` in a new project, which its `.gitignore` (`/target`) does not cover, in a program that says `traces: none` (market readiness item 128). The tester had not isolated which command wrote them.

**What was found.** `corvid test` writes them, and `corvid eval` would too. Both build their runtime in `source_runtime`, which had its own copy of the "where do traces go" rule: `target/trace` beside the source file. `corvid run` uses `corvid_driver::trace_dir_for`, which finds the project's root. Two copies, two answers: the single-source-of-truth fault this repository's rules name. `corvid trace list` reads the project's folder, so it never listed a test's trace either.

`traces: none` is not broken. It declares that a *served* program records no request traces. A trace of a local `corvid run` or `corvid test` is the developer's own file, in the ignored build folder, and is what `corvid replay` reads.

**What this change does.** `source_runtime` calls `trace_dir_for`. A project has one trace folder, `target/trace` at its root.

**Decision.** *Local traces stay on under `traces: none`.* Turning them off would take replay away from every program that serves without recording. The fault was the place, which made private build output look like source.

**Tested.** `test_traces_go_in_the_projects_target`: in a `corvid new` project, `corvid test` and `corvid test src/main.cor` leave two traces under `target/trace`, nothing under `src/`, and the project's `.gitignore` covers the folder. Before the fix the reproduction showed the file under `src/target/trace`. The other `corvid test` and `corvid eval` suites pass.

**Not tested.** `corvid eval` was not run by hand; it shares the function.

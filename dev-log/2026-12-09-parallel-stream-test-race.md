### A parallel stream test depended on which arm asked first

`a_streaming_agent_fails_into_its_reader_and_runs_on_arms_on_both_tiers` failed the `workspace tests (rest)` shard twice on `main` (2026-12-09), on a documentation-only pull request among others: the native binary answered `Moons orbit.|Tides rise.` where the interpreter answered `Tides rise.|Moons orbit.`.

**Cause.** Both `parallel:` arms called the one prompt, and the stand-in model hands out its queued answers in the order the calls arrive. Two arms running at once do not fix that order, on either tier, so the test asked for something the language does not promise.

**Fix, in the test only.** The shared-prompt case gives both calls the same text, so it still shows one streaming agent read by two arms at once and says nothing about who asked first. A second program gives each arm its own prompt and streaming agent, so each arm's answer is fixed whichever runs first.

**Checked.** The new test passed six runs in a row locally. The old failure was not reproduced locally; it was read from the two CI logs.

**Told.** The Mac session, which wrote the test, by message; it was offline.

### A failing test's report has no byte positions

**Why.** Market readiness item 75, found by the second dry run. `corvid test` reported a prompt with no recorded answer as "assert triage(...) == "Urgent" - [2321..2366] prompt `triage` has no recorded answer". The two numbers are byte offsets into the source. A reader cannot turn them into a place, and the report already quotes the assertion that failed.

**What changed.** The test runner words every error it reports (an assertion that stopped with an error, and setup that failed) by what went wrong, through one function, without the positions an interpreter error prints first. `corvid serve` already did the same for what it sends a client.

**Decision.** Leave the positions out; do not turn them into a line and column. The runner has the compiled program, not the source text, and the assertion is quoted beside the message. A line number for an error raised deep inside a called agent would be a real gain and needs the source carried to the report; it is not this slice.

**Proof.** `an_assertion_that_errors_is_reported_without_byte_positions`: a test whose assertion divides by zero, and one whose setup does, report "division by zero" and contain no `[n..` anywhere. The other test-report tests and the interpreter's tests pass.

**Not tested here.** The new test was not run against the old code; the old output is quoted in the second dry run's notes.

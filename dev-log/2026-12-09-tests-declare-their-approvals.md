### A test declares its approvals, and `corvid test` never waits on the keyboard (market readiness, item 4)

**The bug.** `corvid test` used the terminal approver. A test that reached an `approve` printed the request and read a line from the keyboard. With no terminal and its input left open, the usual case in CI, it showed nothing and never ended. With its input closed it read nothing and denied without saying so.

**Fix.** [Proposal](../docs/proposals/test-approval-decisions.md). A `test` or an `eval` starts with `approvals: approve all` or `approvals: deny all` to decide every `approve` its body reaches. One that reaches an `approve` with no line fails at once: "this check reached `approve IssueRefund` and does not say what is decided", with both lines it can write. `corvid test` and `corvid eval` have no approver that reads the keyboard any more.

**How.** The line is on the test's and the eval's syntax-tree and IR nodes. The interpreter's test runner swaps the approver for that test when the line is there. `corvid test`'s runtime carries an approver that refuses with the message, in place of the terminal one. An embedding host that runs tests with its own approver keeps it.

**Decisions.** In the proposal: a declared decision and never a default; no command-line flag; the per-approval form is the widening.

**Proof.** `crates/corvid-driver/tests/test_approvals.rs`: approved, denied, undeclared (fails with the message, without waiting), `approvals` still usable as a name, and a line without `all` refused. `crates/corvid-cli/tests/test_never_waits_for_approval.rs` runs `corvid test` with its input held open and requires it to finish.

**Before and after.** With the terminal approver put back, the CLI test fails after its minute: "`corvid test` was still waiting". With the fix it finishes in a fraction of a second.

**Not checked.** An `eval` with the line. A test from a recorded trace with the line.

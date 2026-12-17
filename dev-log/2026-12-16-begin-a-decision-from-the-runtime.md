### Beginning a decision on an approval is the runtime's, for both servers

**Why.** `corvid serve` got its begin, record and give back in `serve_cmd/begun_decision.rs`. A built server's runner needs exactly the same, and the macOS session asked for it as something to call, not to copy.

**What this change does.**
- `corvid_runtime::approval_decision`: `begin(queue, decider, data_dir, id, tenant)` gives a `BegunDecision` that is given back when dropped without a record, and kept when the request ran and the record failed; `CannotBegin` and its refusal move with it. It holds nothing of a server's state.
- `serve_cmd/begun_decision.rs` keeps only what a server taking several requests at once adds: its own note of what it is deciding, taken first and released last.
- The server's decider is shared (`Arc`), so the decision can hold it.

No answer changes.

**Tested.** Four new runtime tests: a decision dropped without a record is given back; a live decider elsewhere is in progress and a gone one is interrupted; a record ends it; a decision left under the decider's own name is interrupted. The 30 tests of approvals over HTTP, with the three that start two servers, pass unchanged. On Linux.

**Not tested.** A built server calling it; that is the macOS session's next step.

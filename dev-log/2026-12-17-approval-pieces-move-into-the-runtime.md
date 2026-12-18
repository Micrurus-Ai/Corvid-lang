# Two approval pieces move into the runtime

**What.** The first two steps of moving approval decisions into the runtime (NC-5c in [native callers](../docs/proposals/native-callers.md), planned there step by step). Both are pure moves, with no change in any answer:
1. **The one-call approver** (`granted_approval.rs`), which a held request re-runs under once approved, becomes `corvid_runtime::granted_approval`.
2. **The kept-results store** (the store half of `approved_results.rs`) becomes `corvid_runtime::approved_results`. What to keep and who may read it still decide against serve's program, so those two helpers stay in serve until the decisions move.

**Why.** A built server's runner must run an approved request under the same approver, and keep and read results in the same store, so that a request one server held can be decided by the other. corvid-cli is not linked into a built server.

**Gate.**
- `cargo check --workspace --all-targets` after each move.
- Over the batch:
  - serve's approval tests: 7 files, 12 tests;
  - the corvid binary's approval unit tests: 32;
  - the two moved modules' own tests, in their new places: 1 and 3.
- The corpus fails only on `should_fail/tier_disagree.cor`.

**Not tested.** Linux and Windows; CI runs those.

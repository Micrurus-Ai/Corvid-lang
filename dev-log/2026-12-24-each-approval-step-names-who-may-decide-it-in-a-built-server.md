# Each approval step names who may decide it, in a built server

This is the built server's half of item 248. The shared runtime and `corvid serve`'s half shipped in #1261. Design: [an approval step runs once, and names who may approve it](../docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md).

## What changed

- **`reviewers:`.** A built server's route table already carried each entry's whole `@approval` policy, `reviewers` included. The built server's decision server (`approval_endpoint_exports::Deciding`) now answers `DecisionServer::step_policy` from it: the policy's role for a step that names none, and its `reviewers:` rule. That is what `corvid serve` reads from its IR. The 403 `reviewer_decided_earlier_step` check is the shared `approval_decisions::approve`, so it is the same code on both servers.
- **`by "role"`.** `corvid_approve_sync` takes one more argument, the role its `approve` names, or the empty string for none. It calls `Runtime::approval_gate_by`. The code generator passes `IrStmt::Approve`'s `by` as a string constant and releases it after the call.
- **The next step's role.** A built server runs a held request in a child process, which tells the decision what its `GrantedApprover` saw on a grant line (`GrantSeen`). That line now carries `next_role`, from `next_step_role()`. The decision sets it with a new `GrantedApprover::settle_next_role`, so the next step is queued for that role's reviewers.
- **The refusals are gone:** `NotNativeReason::ApprovalStepRule` and both of its checks in `native_ability.rs`.

## The test that runs both

The three tests in `each_approval_step_names_who_may_decide_it` now run the same program on `corvid serve` and on the built server, each over its own SQLite database:

- one person may not approve two steps under `reviewers: different`, and is told why in the same words;
- the reviewer of an earlier step may deny a later one;
- a step named `by "finance"` waits for finance's reviewers and refuses a manager.

The test that a built server refuses the rules by name is removed, because it does not refuse them now.

## Tested and not tested

See the pull request.

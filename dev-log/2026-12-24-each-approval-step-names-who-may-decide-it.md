# Each approval step names who may decide it

Readiness item 248, the `corvid serve` half and the shared runtime part. Design: [an approval step runs once, and names who may approve it](../docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md), approved in writing by the owner on 2026-12-23: `reviewers: different | may_repeat` and `approve X(...) by "role"` as written, required with a warning first, and denial open to every reviewer.

**What.**

- **Grammar.** `@approval` takes `reviewers: different | may_repeat` (optional). `approve` takes `by "role"`. `by`, `different` and `may_repeat` stay ordinary names elsewhere. Both are in `docs/reference/grammar.md`, and the drift test's evidence snippets use them.
- **The checker.**
  - A new `checker/approval_steps.rs` counts, to two, the `approve` statements an entry point can reach. It follows the agents it calls (methods too). An `approve` in a loop or a parallel body, or in an agent reached again through recursion, counts as two.
  - An entry point behind `@approval` that can reach two steps and declares no `reviewers:` is warned with `W0102`, naming the steps. W0102 is on `STOPS_COMPILING`, so `corvid upgrade check` lists it.
  - A role named with `by` is checked as the policy's role is: declared, and granting `approvals.decide` (E0108).
- **`corvid fmt` and `corvid upgrade apply`** write `reviewers: may_repeat` into each `@approval` without the rule, in a file that has two `approve` statements, or one and a loop. The rewrite is proved to be the same program: the tree comparison reads `may_repeat` and no rule as one.
- **The runtime.**
  - `Approver::approve_by(req, role)` is new, with a default that ignores the role: the terminal has one person.
  - `Runtime::approval_gate_by` is the gate the interpreter's `approve` calls.
  - `QueueApprover` queues the step for the named role.
  - `GrantedApprover` keeps the next step's role, and `queue_next_step_as` queues the next step for it, or for the entry point's role (`DecisionServer::step_policy`).
  - `approval_decisions::approve` refuses, under `reviewers: different`, a reviewer who approved an earlier step of the same request (`approver_actor_id`). It answers `403 reviewer_decided_earlier_step` before the request runs. Denial is not checked.
  - The rule is read from the program as it is now, as `may_still_ask` reads the requester's rule. It is not stored with the approval, which keeps the store unchanged.
- **`corvid serve`** answers `step_policy` from the entry point's `@approval`.
- **A built server** refuses `by` and `reviewers: different` by name (`NotNativeReason::ApprovalStepRule`) until its half is built. Its `DecisionServer` keeps the default `step_policy`, today's rule, which is safe only because of that refusal.
- **Codegen.** `corvid-codegen-cl` changed only by a `..` in the `IrStmt::Approve` match and the new field in one test's IR; `ffi_bridge` is unchanged.

**Approvals the runtime asks for itself, checked first (the lesson from #1250).**

- the `approve` statement (`approval_gate`, now `approval_gate_by`);
- an untrusted MCP call (`approve_mcp_call`);
- a store write under an approval policy (`store_dispatch`);
- a confidence-gated tool call (`interp.rs`).

All of them reach the same queue, so `reviewers: different` applies to every step at decision time, and a step with no `by` goes to the policy's role. The compile-time count sees only `approve` statements; counting the others too is filed (item 351 in the pull request).

**Tested.**

- `each_approval_step_names_who_may_decide_it` (4 tests). All 4 failed on the code without the change: the program did not parse. With it:
  - the same reviewer is refused on step two and another approves it;
  - the earlier reviewer may deny;
  - a step named `by "finance"` refuses a finance reviewer on the manager's step and a manager on the finance step, and finance approves it;
  - a built server refuses the program by name.
- `approval_step_rules` (checker, 4 tests):
  - the warning, its steps, hint and stops-compiling flag;
  - no warning with a rule or one step;
  - a loop and a called agent count as two;
  - `by` with an undeclared role and with one that cannot decide.
- `who_may_approve_each_step` (syntax, 3) and `grammar_drift`.
- `old_spellings`: the rule written in, once, after a trailing comma, not where declared, not for one step.
- `upgrade_preview`.
- `queue_approver`: a step queued for its role.
- `several_approvals_in_one_request`, `an_approval_does_what_comes_before_it_once`, `serve_approval_as_shown` and `a_served_action_reaches_its_mcp_servers`.

**Not tested / not built.**

- The approvals page does not yet hide **Approve** from the reviewer of an earlier step, or show a step's role. The click is answered with the 403 sentence. This is slice 7 of the proposal.
- The terminal prompt does not show the role `by` names.
- A built server: refused by name.

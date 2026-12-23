# A built program shows an approval's declared risk

**What was missing.** An action's `@approval(risk: "...")` is shown on the approval card for every `approve` that runs while the action runs, in a helper it calls too. The interpreter did this from #864. A built program showed `risk: not declared` on every card. #863 was closed with the interpreter's half, and its last comment was this session's plan for the native half, which was never built. Rule 21 says a feature is done only when both run it. Found 2026-12-23 while checking an out-of-date row on the "what works today" page.

**The native half**, as #863's plan set out:
- `corvid-runtime/src/ffi_bridge/declared_risk.rs` is new. It holds a per-thread stack of the running actions' risks, entered by `corvid_declared_risk_enter(risk)` and left by `corvid_declared_risk_leave()`.
- A parallel arm starts with a copy of the stack of the code that started it. The arm scheduler swaps that copy in whenever the arm runs, as it swaps the arm's gate, so an arm never reads a sibling's risk.
- `corvid_approve_sync` reads the innermost risk and runs the approval inside `approvals::with_declared_risk`, the same scope the interpreter uses. The rule for what the card shows stays in one place.
- The code generator: an action agent whose `@approval` declares a risk enters it after its agent frame begins, and leaves it at every return, beside the frame's own leave. The risk is read from `IrAction::approval`, as the interpreter reads it. No other agent pays anything.

**Design.** The plan considered riding on the agent frames that native code already enters and leaves. Those do nothing unless a trace is recorded, so the risk has its own small stack, and only actions that declare a risk touch it.

**Tested.**
- `declared_approval_risk` runs two programs on the interpreter and natively. The first is an action whose `approve` is in a helper, then the helper called outside any action. The second is an action whose `approve` runs in a `parallel for`'s arms, then the helper outside. Both tiers show `ticket change`, `not declared` and `bulk close`, `bulk close`, `not declared`.
- Before the change, the first program showed `not declared` twice natively.
- Also passed:
  - corvid-runtime lib (949, including the new stack test) and corvid-codegen-cl lib (74);
  - codegen parity (445), `baseline_rc_counts`, `ffi_bridge_smoke`, `replay_native`;
  - the built-server approval tests `several_approvals_in_one_request`, `two_servers_run_an_approved_request_once`, `a_route_and_an_approval_refuse_alike` and `the_requester_can_read_their_own_approval`;
  - `cargo check --workspace --all-targets`.

**Not tested.** A library build's approval (`corvid build --target cdylib`) shows the risk through the same export, but no test drives one. A built server's approvals are decided by the queue, whose answers do not carry the risk on either server.

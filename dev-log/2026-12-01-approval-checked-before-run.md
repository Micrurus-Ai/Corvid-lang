# 2026-12-01: An approval is checked before its held request runs

**What was wrong.** `POST /__approvals/<id>/approve` ran the held request first, then asked the approval queue to record the decision. Since 33Q2 the request runs first, so a failed handler can be retried without approving again. But the queue's rules were checked only at that recording step, after the run:
- an approval past its expiry;
- an approval delegated to another reviewer.

So either one ran its request, an irreversible write included, and only then answered `500`. Found 2026-12-01 by three of the runbook audits independently.

**What shipped.**
- `refuse_before_running` in `serve_cmd.rs` runs before the held request.
  - **Past its expiry:** it marks the approval `expired` and answers `410 approval_expired`. The request does not run, and approving again is `409`, because the approval is no longer pending.
  - **Anything else the queue's `authorize_approval_transition` refuses,** such as a delegation to someone else: it answers `403 approval_refused` with the queue's reason.
- The recording step still checks the same rule afterwards, as defense in depth.
- **Test:** `serve_actions::an_expired_approval_does_not_run_its_request`.

**Decision.** `410 Gone` for expiry, because the approval cannot be approved any more and the remedy is to send the request again. `403` for the queue's other refusals, which are about who is deciding.

**Across the tiers.** A page's approval inbox and an assistant asking a person to approve both decide through this route. Neither can now run a request whose approval has lapsed.

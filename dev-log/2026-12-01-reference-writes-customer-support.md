# 2026-12-01: The customer support app's writes run end to end (reference-app writes RW-1)

**What shipped.**
- **A connector for the writes.** The customer support app's five dangerous writes (send a reply, issue a refund, escalate, close a ticket, apply a credit) are now operations of a `helpdesk` connector. It declares `modes: [mock, real]`, a bearer `HELPDESK_TOKEN` secret and a `mock:` receipt per operation, marked `mock`. Before, they were tools with no implementation, so an approved write failed with an unknown-tool error. [Proposal](../docs/proposals/reference-app-writes-as-connectors.md)
- **End to end under mock.** With `corvid serve --mode mock`, a refund request answers `202`, a granted reviewer approves it, and the reply is the mock receipt. With no mode, serve refuses to start (`E5205`). Tests: `reference_app_writes.rs`.
- **The tests that start or deploy the reference apps** now state a mode for an app with connectors, as an operator must.
- **The runbook** boots with `--mode mock` and describes the connector.

**Found and fixed: an approved request ran on a runtime built from scratch.** `POST /__approvals/<id>/approve` built a fresh runtime for the re-run, which dropped:
- the connector mode and connector calls, so every approved request that reached a connector failed with "no selected mode";
- the model wiring and the caller's provider tokens.

It now runs on the served runtime with only the approver swapped (`Runtime::with_approver`), as every other request already did. This is a separate commit. Four `ServeState` fields that only the old builder read are gone.

**Decision.** Mock is a mode the operator names, never a default. A `tools.py` returning receipts would have made a deployed app report refunds it never issued. The proposal has the comparison.

**Next.** RW-2 to RW-5: code maintenance, finance operations, personal executive and personal knowledge. Then RW-6: the remaining runbooks.

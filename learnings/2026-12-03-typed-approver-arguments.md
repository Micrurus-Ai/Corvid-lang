# 2026-12-03: an approver reads each approval's arguments as their types

An approver file can give an approval an agent of its own, named after the approval in snake case: `approve IssueRefund(amount, order_id)` is decided by `approve_issue_refund(site: ApprovalSite, amount: Decimal, order_id: String, ctx: ApprovalContext)`. The agent reads `amount` as exact money, so `amount > 500.00` needs no text parsing. `approve_site` still decides every approval with no agent of its own. In an approver file, every agent whose name starts with `approve_` is a policy, so name a helper agent otherwise. In a library, loading checks each such agent against the approval it decides and refuses one whose arguments differ, naming what the approval passes.

`ApprovalContext.budget_remaining_usd: Float` is now `budget_left: Option<Decimal>`, `None` when there is no budget. A policy that reads the old field no longer loads, and says which field. In a library the budget is `None` for now; passing it is on the roadmap.

An approver that fails while deciding now denies the approval, with the failure as its reason, instead of passing it to the host callback.

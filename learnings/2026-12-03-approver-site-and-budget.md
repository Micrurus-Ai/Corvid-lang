# 2026-12-03: approvers in a library see where they are asked and the budget left

An approver loaded into a compiled library now receives the approval's real site: `site.agent_context`, `site.declared_at_file` and `site.declared_at_line`. It also receives `ctx.budget_left`, what the agent's `@budget` still allows, as exact money. Before, it saw only the approval's label and no budget. A policy such as "allow only while at least $0.25 is left" now works in a library.

# 2026-12-01: a resumed job's spending is counted once

When a durable job runs again and its journal answers a call it already made, that call costs nothing this run: its usage event reads $0 and is marked `journaled`, with the original cost beside it. So spending totals across every run of a job count each paid call once. The call still counts toward the agent's `@budget`, so the whole job stays within its budget.

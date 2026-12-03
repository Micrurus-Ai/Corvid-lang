# 2026-12-03: The application contract lists each schedule

**What shipped (SC-1 of [schedules in the contract](../docs/proposals/schedules-in-the-contract.md); agreed by frontend development 2026-12-03).**
- **The section:** the contract gains `schedules`, in source order. Each entry has:
  - `id`, `cron` and `zone`;
  - `runs` (the agent) and `action` (set when that agent is a declared action, `null` otherwise);
  - `missed`, in the source's words, and `retries`;
  - `effects`, from the schedule's `uses` row.
- **Left out on purpose:** arguments, because they can name a tenant or a person.
- **Older contracts:** the section is left out when empty, and a contract without it still reads (tested).
- **One id rule:** `corvid_ast::schedule_ids` is now the only place schedules are named (`schedule:<agent>`, `#2` for a second of one agent). `corvid graph` and the contract both call it, so a page links a contract schedule to the same one in the graph. The graph had its own copy of the rule.
- **The TypeScript client:** exports `interface Schedule` and `const schedules: readonly Schedule[]`. When the program declares its own `Schedule`, they are named `CorvidSchedule`. The Python, Kotlin and Swift SDKs generate callers, and schedules expose nothing to call, so they need nothing.
- **Correction to the proposal:** it said `corvid schedule run` uses the same id. Its queue manifest ids are `sched_<agent>_<n>`, and changing them would orphan the schedules existing queues hold, so they stay as they are. The contract id matches the graph.
- **Tests:**
  - `the_contract_lists_each_schedule_with_its_policy`: three schedules, an action, two of one agent, `null` action, older contract;
  - `the_client_exports_the_schedules_typed`: plain, renamed, and absent.

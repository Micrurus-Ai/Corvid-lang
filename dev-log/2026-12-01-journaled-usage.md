# 2026-12-01: a call served from a job's journal is counted once in spending

**What shipped.** A model call a durable job's journal serves, whole or streamed, is recorded through `Runtime::record_journaled_usage`:
- it is left out of the usage ledger, so `llm_usage_totals_by_provider` and the observation summary count only calls that reached a provider;
- its trace `llm.usage` event carries `cost_usd: 0`, `journaled: true` and `journal_cost_usd`, the cost first paid. So lineage and `corvid observe` over every run of a job count each call once, and an audit still sees what the call cost when it was made;
- it still counts toward an open `@budget` at that first cost. The interpreter also charges its budget from the response's usage, as before.

**Why.** Filed by the streamed-journal slice: a resumed job's served calls were recorded at their original cost, so spending summed over a job's runs showed more than was paid.

**Decision.** A served call stays out of the ledger instead of being entered at $0. The ledger is provider usage, a call count included, and a served call made no provider call. The budget keeps the first cost because a budget is about the agent's whole work, not one run of it.

**Tests.** `corvid-runtime` `a_streamed_answer_in_a_durable_job_is_journaled_and_served_in_its_chunks`: the served call is not in the ledger, and its event is $0, journaled, with the $0.11 first paid beside it.

# A job budget that is not a number is refused

**What was weak.** Readiness item 327. The durable queue took dollar amounts and quietly changed the ones it did not like:

- a loop's spend limit that was negative, NaN or infinite was dropped (`queue/loops.rs`), so the loop ran with no spend limit at all;
- a job's budget, and a schedule's budget, that was not above zero became `0.0` (`queue/enqueue.rs`, `queue/mod.rs`, `queue/schedules.rs`);
- a loop step's spend that was negative or not a number was recorded as nothing (`queue/loops.rs`), hiding what the step spent.

A spend limit is a cost policy, and a cost policy that vanishes without a word is what "No hidden defaults" forbids.

**The change.** One check, `queue::checked_dollar_amount(field, value)` in `crates/corvid-runtime/src/queue/dollar_amount.rs`, used by every place the queue stores a dollar amount: the in-memory and durable `enqueue` paths (the idempotent one checks before it looks the key up, so a bad budget is refused whether or not the key exists), `upsert_schedule`, `set_loop_limits` and `record_loop_usage`. A negative, NaN or infinite amount is refused with a `RuntimeError` naming the field and the values allowed, as the queue already refuses an empty task name, and nothing is stored:

> std.queue loop limit max_spend_usd must be a number of dollars, zero or more, such as 0.25; -1 is not

**Where these amounts are set.**

| Where | Before | Now |
| --- | --- | --- |
| `corvid jobs enqueue --budget-usd` | stored as 0 | refused, exit 1, no job stored |
| `corvid jobs schedule add --budget-usd` | stored as 0 | refused, exit 1, no schedule stored |
| `corvid jobs loop limits --max-spend-usd` | limit dropped, loop unbounded | refused, exit 1, no limits stored |
| `corvid jobs loop record --spend-usd` | recorded as 0 | refused, exit 1, nothing recorded |
| The queue's Rust API (`enqueue*`, `upsert_schedule`, `set_loop_limits`, `record_loop_usage`) | as above | refused by name |
| A schedule declared in source, a server's durable run (`corvid serve` and a built server) | always pass `0.0` | unchanged |

No Corvid source sets a job budget or a loop spend limit: `@budget` is the agent's own cost ceiling, checked by the compiler and held at run time on both engines, and is not this. So there is no constant for the checker to refuse, and no program whose meaning changes. The values reach the queue only from the command line and the runtime's API.

**Zero.** Zero stays allowed everywhere, with the meaning it already had. A job or schedule budget of zero carries no budget: it is the default of `--budget-usd`, and what a source schedule and a server's durable run pass. A loop spend limit of zero lets the loop spend nothing, so the first cent stops it, as it did before (the old filter kept zero). Refusing zero would refuse every job enqueued today without a budget, which is a change of meaning this fix does not make.

**Alternatives.**
- A `clap` parser on each flag naming the flag: it would refuse before the state file is opened, but it would be a second copy of the rule. The runtime's refusal already names the field (`job budget_usd` for `--budget-usd`), and covers the API too.
- Treating NaN as "no limit": a limit written and then ignored is the bug.

**Tested.**
- `corvid-runtime` unit tests: `checked_dollar_amount` keeps zero and positive amounts and refuses -1, NaN, inf and -inf by name; enqueue on both queues and the idempotent path, schedule upsert, loop limits and loop usage each refuse a bad amount and store nothing; a zero spend limit stops a loop at its first cent. The four queue tests failed before the change (they got `Ok`) and pass after.
- `corvid-cli` test `jobs_refuse_a_dollar_amount_that_is_not_zero_or_more` runs each of the four flags with a bad amount, sees exit 1 and the message, and finds nothing stored. It failed before the change.

**Not tested.** No test runs both engines, because no program can set these amounts: the only program-side path, a server's durable run, passes a fixed `0.0` through the same runtime function on `corvid serve` and a built server.

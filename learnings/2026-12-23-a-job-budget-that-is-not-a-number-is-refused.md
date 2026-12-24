# A job budget that is not a number is refused

Every dollar amount the durable job queue stores must be a number of dollars, zero or more: a job's budget, a schedule's budget, a loop's spend limit and a loop step's spend. A negative, NaN or infinite amount is refused where it is set, by name, and nothing is stored:

```text
$ corvid jobs loop limits --job job_1 --max-spend-usd=-1
error: std.queue loop limit max_spend_usd must be a number of dollars, zero or more, such as 0.25; -1 is not
```

Before, such a spend limit was dropped, so the loop ran with no limit, and such a budget was stored as zero without a word.

| Flag | Field named in the refusal |
| --- | --- |
| `corvid jobs enqueue --budget-usd` | `job budget_usd` |
| `corvid jobs schedule add --budget-usd` | `schedule budget_usd` |
| `corvid jobs loop limits --max-spend-usd` | `loop limit max_spend_usd` |
| `corvid jobs loop record --spend-usd` | `loop usage spend_usd` |

Zero means what it meant before. A budget of zero carries no budget; it is the default when `--budget-usd` is left out, and what a schedule declared in source and a server's durable run carry. A spend limit of zero lets the loop spend nothing: the first cent stops it.

No Corvid source sets these amounts. An agent's `@budget($0.20)` is its own cost ceiling, checked by the compiler, and is a different thing.

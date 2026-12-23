# A job budget that is not a number is refused

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

A dollar amount given to the durable job queue that is negative, NaN or infinite is now refused by name, and nothing is stored:

| Set by | Before | Now |
| --- | --- | --- |
| `corvid jobs loop limits --max-spend-usd` | the limit was dropped and the loop ran with no spend limit | refused: `std.queue loop limit max_spend_usd must be a number of dollars, zero or more, such as 0.25; -1 is not` |
| `corvid jobs enqueue --budget-usd`, `corvid jobs schedule add --budget-usd` | stored as `0` | refused, naming `job budget_usd` or `schedule budget_usd` |
| `corvid jobs loop record --spend-usd` | recorded as `0` | refused, naming `loop usage spend_usd` |

Zero, and any positive amount, are taken as before. A budget of zero carries no budget; a spend limit of zero lets the loop spend nothing.

## Who is affected

A script that passed a negative, NaN or infinite amount to one of these flags. It now exits with `1`.

## What to do

Pass a number of dollars, zero or more. Leave `--budget-usd` out, or pass `0`, for a job with no budget.

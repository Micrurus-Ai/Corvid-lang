# 2026-12-11: a schedule declared `missed: skip` runs

```corvid-fragment
schedule "0 8 * * *" zone "America/New_York" -> daily_brief("user_123"):
    missed: skip
    retries: 0
```

This schedule now runs at eight every morning. Before this fix it never ran: the scheduler counted the run that was due as one it had missed, and `skip` skipped it.

What `missed:` decides is the runs that came due while no scheduler was running, because the server was down or `corvid schedule run` had not been started:

- `skip`: they never happen.
- `run once`: one run stands for all of them.
- `run each, up to N`: the most recent N run.

A run that comes due while the scheduler is running is on time, and always runs.

`corvid schedule run` now prints a line when it skips runs, so a schedule that is not running says why.

If you wrote `missed: run once` or `run each` to get a schedule to run at all, you can go back to `skip` where that is what you meant.

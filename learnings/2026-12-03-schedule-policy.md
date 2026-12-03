# 2026-12-03: A schedule says what happens to missed and failed runs

A `schedule` now declares two things:

```text
schedule "0 2 * * *" zone "America/New_York" -> nightly_rollup("tenant-1"):
    missed: run each, up to 7
    retries: 2
```

- **`missed:`** says what happens to the runs missed while the scheduler was down:
  - `skip`: they never happen;
  - `run once`: one run stands for all of them;
  - `run each, up to N`: the most recent N fire, and older ones are skipped.
- **`retries:`** is how many times a failed run is retried before it is dead-lettered. Use `0` for a job that is unsafe to repeat, such as one that sends a message.

Both are required (`E0283`). To keep the behavior an older program had, run `corvid upgrade apply`: it writes `missed: run once` and `retries: 3`.

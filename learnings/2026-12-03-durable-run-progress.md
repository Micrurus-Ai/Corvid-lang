# 2026-12-03: Overnight batch runs show their progress

A durable action run, one that reaches a `with batch` prompt, now reports its fan-out progress in `GET /runs/<run>` and on `/runs/<run>/progress`, exactly as an ordinary run does: for example, "12 of 40 finished".

- The counts are kept with the run, so they survive a server restart.
- A page that reopens never sees the counts go down.

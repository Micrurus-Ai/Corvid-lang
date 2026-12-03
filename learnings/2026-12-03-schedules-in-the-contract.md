# 2026-12-03: Pages can see a program's schedules

The application contract now lists each `schedule`: when it runs, in which time zone, what it runs, and what happens after an outage (`missed`, `retries`). The TypeScript client exports the list as `schedules`, so an operations page can show "runs at 2:00 in New York; missed runs: run each, up to 7" without reading the source. Arguments are never included.

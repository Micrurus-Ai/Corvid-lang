# 2026-12-03: `corvid graph` shows what a schedule does after an outage

Each schedule in `corvid graph` now shows its declared policy:

```text
schedule 0 2 * * * UTC -> rollup (missed: run each, up to 7, retries: 2) (nightly.cor:4)
```

- The Mermaid chart shows the policy on a second line of the schedule's node.
- The JSON document carries `missed` and `retries` for each schedule.

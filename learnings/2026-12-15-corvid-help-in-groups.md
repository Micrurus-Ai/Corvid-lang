# 2026-12-15: `corvid --help` is grouped

`corvid --help` now lists its commands under what they are for:

```text
Start:            new, doctor, tour, repl
Write and check:  check, fmt, test, verify, graph
Run:              run, serve, act, dev, build
Database and background work, AI calls, People and approvals,
Packages and capabilities, Ship, Proof of what was built, Maintain
```

Every command is still there and runs as before. The first page shows one sentence for each; `corvid <command> --help` shows the rest.

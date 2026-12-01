# How many durable runs work at once

**Status:** built 2026-12-02. Frontend agreed 2026-12-02 that `runs at once: <INT>` is safe for the shared parser: `at` and `once` are recognized only after `runs` in a `server` block, and a run waiting for a slot reads `queued`.
**Owner:** backend and AI (Mac session).
**Roadmap:** filed by [durable action runs](durable-action-runs.md) DR-2.

## The problem

`corvid serve` runs a program's durable action runs with one worker, one run at a time. A run that waits on a provider releases it, so waiting runs never hold it. But a run that is busy, such as a long fan-out or a chain of ordinary prompts before its batch, makes every other run queue behind it. One at a time is also a choice nobody wrote: how hard to work the providers, the database and the machine is a load and cost decision, and Corvid's rule is that such a decision is declared, never assumed. `parallel for` already requires `at most N` for the same reason.

## The design

```corvid
server app:
    runs kept: 168 hours
    runs at once: 4
```

- **Declared.** `runs at once: N` says how many durable runs may be busy at once, from 1 to 256, as `parallel for`'s `at most` is. A program with a durable action must declare it, beside `runs kept:`, or `corvid serve` refuses to start, naming the line to write. Before this, serve assumed 1.
- **One count for the program.** Like `runs kept:`, it is declared once. Two servers declaring different counts refuse to start.
- **What it bounds.** The worker leases a ready run whenever fewer than N are busy, and each run renews its own lease while it works. A waiting run holds no slot. Runs started by `corvid jobs run` beside the server are bounded by that command's own `--workers`.
- **Order.** Ready runs are leased in the queue's order, so no run is passed over indefinitely.

## Across the tiers

- **Backend:** a deployment that handles many overnight jobs at once says how many, in one line, and gets it.
- **Frontend:** no change to the run receipt. A run waiting for a slot reads `queued`, as today.
- **AI:** an assistant starting several durable actions sees them queue and run within the declared count. It cannot raise it, because the count is in the source.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Keep one at a time | A hidden default for a load choice. It also leaves a busy run blocking every other. |
| A default such as 4 | The same hidden choice, larger. |
| A `corvid.toml` setting | Where the load limit belongs is beside `runs kept:`, the other durable-run policy, in source. A deployment that needs another number changes one line. |
| `at most 4 runs` | Reads well alone, but `runs kept:` and `runs at once:` read as a pair in the server block. |

## Question for frontend development

1. `runs at once: <INT>` in a `server` block, from 1 to 256, beside `runs kept:`: is it safe for your parser?

## Slices

- [x] DC-1 (2026-12-02). The grammar, the range check and the startup refusal. The worker leases up to N runs at once, each renewing its own lease. A test shows N busy runs working at once and the next one queued.

## Not in scope

- A per-action count. One count for the program's durable runs comes first.

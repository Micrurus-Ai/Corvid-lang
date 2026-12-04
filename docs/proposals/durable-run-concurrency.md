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

1. (Answered yes, 2026-12-02.) `runs at once: <INT>` in a `server` block, from 1 to 256, beside `runs kept:`: is it safe for your parser?

## Slices

- [x] DC-1 (2026-12-02). The grammar, the range check and the startup refusal. The worker leases up to N runs at once, each renewing its own lease. A test shows N busy runs working at once and the next one queued.

## DC-2: a count for one action (proposed 2026-12-03)

### The problem

`runs at once: 4` is shared by every durable action. One heavy action, such as re-summarizing a whole archive with a batch prompt per document, can be started many times and fill every slot, so a light, urgent action, such as a single customer's report, waits behind it. The program can say how many runs work at once, but not that one action may use only some of them.

### The design

```corvid
server app:
    runs kept: 168 hours
    runs at once: 4

@approval(...)
action summarize_archive(folder: String) -> ArchiveReport requires role("staff"):
    runs at once: 1
    assistants: confirm "Summarize every document in the folder"
    ...

action customer_report(customer: CustomerId) -> Report requires role("staff"):
    ...
```

- **Where it reads.** `runs at once: N` among an action's first lines, beside `assistants:`, in either order. It is a fact about that action, so it sits on the action, and it uses the same words as the server's line, so a reader who knows one knows the other.
- **What it means.** At most N runs of this action are busy at once. They still count toward the server's `runs at once:`. A ready run of an action at its count stays `queued`, and the worker leases the next ready run of another action, so `customer_report` above always has three slots it can use.
- **Checked.** N is from 1 to the server's `runs at once:` (a larger number could never be reached, so it is an error naming both lines). Only a durable action's runs wait in the queue, so on any other action the line is an error that says so.
- **Optional, and not a hidden default.** Leaving it out means the action shares the program's declared count, which the author wrote. No limit is invented.
- **Order.** Ready runs are still leased in queue order, skipping only actions at their count, so no run is passed over once its action has a free slot.

### Across the tiers

- **Backend:** the queue skips a run whose action is at its count, using the action name each durable run already records.
- **Frontend:** nothing new to parse in the contract. A run waiting for its action's slot reads `queued`, as a run waiting for any slot does today. The action's line is grammar the shared parser reads.
- **AI:** an assistant offered `summarize_archive` can start it many times, and the runs queue one at a time. It cannot crowd out the actions people use, and it cannot change the count, which is in the source.

### Alternatives considered

| Alternative | Why not |
| --- | --- |
| In the server block: `runs at once: 4, summarize_archive: 1` | It puts an action's limit away from the action, and the line grows with every limited action. |
| `at most 1 run` on the action's header line | The header already carries the inputs, the type, `uses` and `requires`; a limit there is hard to find. |
| A weight per action (`summarize_archive` takes 2 slots) | Harder to reason about, and a count answers the problem this solves. |
| Priorities | A larger design that needs starvation rules; a count per action is the simple form that removes the failure. |

### Question for frontend development

2. `runs at once: <INT>` as one of an action's first lines, beside `assistants:` and in either order: is it safe for your parser? `runs`, `at` and `once` stay contextual words.

### Slices

- [x] DC-2. The grammar, the checks (range, at most the server's count, durable actions only), the lease that skips an action at its count, and a test where a heavy action at its count leaves a light action's run free to start. Built 2026-12-04, after a working day without objection. The range is `E0731` (now naming its owner, a server or an action). Whether the action is durable and within the server's count is known where the contract is, so `corvid serve` refuses to start, naming the action, rather than the checker. The queue already held a per-task lease limit (`set_task_concurrency_limit`) and leased in order, skipping a task at its limit, so each durable action's run limit is written there at start: its own count, or the server's when it declares none, so a removed line lifts the limit an earlier start set. Tests: `an_actions_first_lines_take_runs_at_once_beside_assistants_in_either_order`, `an_actions_own_count_is_refused_where_it_could_limit_nothing` and `an_action_at_its_own_count_waits_while_another_action_runs`.

## Not in scope

- Weights and priorities between actions.

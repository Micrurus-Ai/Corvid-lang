# A schedule declares what happens to a missed run and a failed one

**Status:** proposed 2026-12-02; SP-1 built 2026-12-03 after one working day without objection. **Shared grammar:** this changes `schedule_decl`, which frontend development parses too, so it is posted here first and built after one working day without objection.

**Problem.** `corvid schedule run` registers every schedule with two choices the source never made (`crates/corvid-cli/src/commands/schedule.rs`):
- **Missed runs:** `fire_once_on_recovery`. After the scheduler was down, one run fires for all the runs it missed.
- **Failed runs:** 3 retries, with a linear delay.

Both have more than one reasonable answer, and both matter:
- **Missed runs:** a nightly invoice run that missed three nights could rightly want all three, one, or none.
- **Failed runs:** a job that sends a message may be unsafe to retry at all, while a read-only rollup can retry freely.

The runtime already implements every missed-run policy (`ScheduleMissedPolicy`: skip, fire once, all within a bound). Only the source cannot say which one applies. The laws forbid this ("No hidden defaults for consequential policy"): the source must declare it, and omitting it is a compile error naming the choice.

## The design in a realistic program

```corvid
schedule "0 2 * * *" zone "America/New_York" -> nightly_invoices("tenant-1") uses billing:
    missed: run each, up to 7
    retries: 2

schedule "*/15 8-18 * * 1-5" zone "America/New_York" -> follow_up_scan("tenant-1"):
    missed: skip
    retries: 0
```

- **`missed:`** is one of:
  - `skip`: the missed runs never happen;
  - `run once`: one run stands for all that were missed, today's behavior;
  - `run each, up to N`: each missed run fires, at most N, so a long outage never floods the queue.
- **`retries:`** is a count, `0` included. A failed run is retried that many times with the queue's backoff, then dead-lettered.
- **Both are required.** A schedule without them is `E0283 schedule policy required`, naming the missing line and its allowed values. A program cannot back into a retry policy by silence.
- **Existing programs:** `corvid upgrade` adds `missed: run once` and `retries: 3`, the behavior they have today, so upgrading changes no running schedule. The reference apps and examples are upgraded in the same slice.

## Alternatives considered

- **Defaults with an optional block.** That keeps today's silent choice, which is the problem. It is not allowed for a consequential policy.
- **Flags on `corvid schedule run`.** Then the policy lives in a deploy script, not beside the job it governs, and differs between environments without the source saying so.
- **One word, such as `catch_up: true`.** It cannot say "each, up to N", which is what keeps a long outage from flooding the queue.
- **`missed: fire_once_on_recovery`,** the runtime's internal name. `run once` reads as the plain description of what happens.

## Across the tiers

- **Backend:** the schedule manifest carries the declared policy, and the runtime already executes it.
- **UI:** the developer console and the agent graph can show each schedule's missed-run and retry policy from the contract, so an operator sees it without reading source.
- **AI:** an assistant asked "will tonight's invoices run if the server was down?" reads the declared policy instead of guessing.

## Slices

- **SP-1:** the grammar, the checker error and the manifest read from source, with `corvid upgrade` writing today's behavior into old programs, and the examples and reference apps upgraded.
- **SP-2:** the contract and agent graph show each schedule's policy.

## Non-scope

- **A backoff shape per schedule.** The queue's backoff stays shared.
- **Per-schedule budgets.** The manifest's `budget_usd` is a separate item.

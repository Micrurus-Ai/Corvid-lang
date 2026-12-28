# Jobs and schedules

Durable background work in Corvid is built on top of two shipped
surfaces:

- **`agent`** — the language-level declaration for any callable that
  composes effects and returns a typed value. The same `agent` you
  write for an interactive call is what runs as a background job; the
  durability + scheduling happens at the queue layer, not the source
  layer.
- **`schedule`** — the language-level cron trigger that points at an
  agent call.

There is no separate `job` keyword. Treating background work as
`agent` + `schedule` keeps one safety story (effects, approvals,
budgets, replay) instead of two.

## What `std.jobs` gives you

A durable job runner with:

- Multi-worker async pool (`corvid jobs run --source <path>.cor --workers=N`).
- Governed-cron scheduler runner (`corvid schedule run --source <path>.cor`)
  that fires `schedule` declarations through the same pool.
- Lease-based exclusivity (no two workers run the same job).
- Idempotency keys (no double-side-effect under concurrent retry).
- Retry / backoff / dead-letter queue (configured per enqueue, not as
  source attributes — see "Configuring retries" below).
- Cron schedules with DST-aware timezone handling.
- Step checkpoints for durable agent runs (resume after crash).
- Table reads and writes made once: a job that runs again is answered
  what its earlier attempt read and wrote, and writes no row twice (see
  [Tables, "In a durable job"](../reference/tables.md#in-a-durable-job)).
- Approval-wait state via `corvid jobs wait-approval` (pause, await
  operator approval, resume).

## Defining the job body

```corvid
effect email_effect:
    cost: $0.05

effect summary_effect:
    confidence: 0.85

tool gmail_recent(user_id: String, since: String) -> String uses email_effect
tool gmail_send(user_id: String, message: String) -> Nothing dangerous uses email_effect
prompt summarise(text: String) -> String uses summary_effect:
    "Summarise: {text}"

@replayable
@budget($0.20)
agent daily_brief(user_id: String) -> String uses email_effect, summary_effect:
    inbox = gmail_recent(user_id, "yesterday")
    summary = summarise(inbox)
    approve GmailSend(user_id, summary)
    gmail_send(user_id, summary)
    return summary
```

The worker needs the tools' implementations. Build them as a Rust `#[tool]` crate with `crate-type = ["cdylib"]` and start the worker with `--with-tools-cdylib`, the flag `corvid serve` takes, or write them in a `tools.py` beside the program:

```sh
corvid jobs run --source app.cor --with-tools-cdylib target/release/libgmail_tools.dylib
```

A tool nothing implements fails its job by name, saying which flag supplies it.

`@replayable` lets `corvid replay` reproduce the run deterministically;
`@budget` is the compile-time cost ceiling. Both are stable AgentAttribute
surfaces.

## Scheduling

```corvid skip
# Snippet (visibly opted out of the docs-as-code drift gate
# because it relies on names declared in the previous block).
schedule "0 8 * * *" zone "America/New_York" -> daily_brief("user_123") uses email_effect, summary_effect:
    missed: skip
    retries: 0
```

A schedule says what happens to the runs it missed and to a run that
fails, because both have more than one right answer. A run is missed
when it came due while no scheduler was running: the server was down,
or `corvid schedule run` had not been started. A run that comes due
while the scheduler is running is on time and always runs, whatever
`missed:` says.

- `missed:` is `skip` (the missed runs never happen), `run once` (one run
  stands for all that were missed) or `run each, up to N` (each missed run
  fires, the most recent N of them, so a long outage never floods the
  queue; older ones are skipped and reported).
- `retries:` is how many times a failed run is retried with the queue's
  backoff before it is dead-lettered, `0` included.

Both are required: a schedule without them is `E0283`. The brief above
sends an email, so it is not retried and a missed morning is skipped
rather than sent late. A read-only rollup could take `retries: 3` and
`missed: run each, up to 7`. `corvid upgrade apply` adds `missed: run
once` and `retries: 3`, the behavior schedules had before the lines
existed, to a program written earlier.

The application contract lists each schedule under `schedules`, so an
operations page or an assistant can show when a job runs and what an outage
does to it, without the source:

```json
{"id": "schedule:daily_brief", "cron": "0 8 * * *", "zone": "America/New_York",
 "runs": "daily_brief", "action": null, "missed": "skip", "retries": 0,
 "effects": ["email_effect", "summary_effect"]}
```

- **`id`:** the name `corvid graph` gives the schedule, with `#2` for a
  second schedule of one agent.
- **`action`:** set when the scheduled agent is a declared action, so a page
  can link to what an assistant may also call.
- **Arguments:** never listed, because they can name a tenant or a person.

The TypeScript client exports the list as `schedules`, typed `Schedule`. It
is named `CorvidSchedule` when the program declares a `Schedule` type of its
own.

The cron expression supports the standard 5-field shape. The `zone`
clause is required for any schedule that should respect a specific
timezone (DST-aware via `chrono-tz`). The effect row at the schedule
declaration must match what the called agent uses — the resolver
checks this.

A self-contained version that compiles cleanly:

```corvid
effect email_effect:
    cost: $0.05

effect summary_effect:
    confidence: 0.85

tool gmail_recent(user_id: String, since: String) -> String uses email_effect
tool gmail_send(user_id: String, message: String) -> Nothing dangerous uses email_effect
prompt summarise(text: String) -> String uses summary_effect:
    "Summarise: {text}"

@replayable
@budget($0.20)
agent daily_brief(user_id: String) -> String uses email_effect, summary_effect:
    inbox = gmail_recent(user_id, "yesterday")
    summary = summarise(inbox)
    approve GmailSend(user_id, summary)
    gmail_send(user_id, summary)
    return summary

schedule "0 8 * * *" zone "America/New_York" -> daily_brief("user_123") uses email_effect, summary_effect:
    missed: skip
    retries: 0
```

## Running the runner

Two runners share the same durable queue and executor:

```sh
# Governed cron: registers every `schedule` declaration in the source
# as a durable schedule, then fires due jobs through the worker pool.
corvid schedule run --source app.cor --workers=4

# Plain worker pool over already-enqueued jobs (no cron ticking).
corvid jobs run --source app.cor --workers=4
```

`corvid schedule run` is how `schedule` declarations execute: each
declaration becomes an upserted schedule manifest (stable id, so
re-running after an edit updates cron/args in place while the fire
cursor carries over), a tick loop enqueues due fires idempotently
(each schedule's declared `missed:` policy applies after downtime), and the worker pool executes the target agent
through the interpreter. Scheduled agents inherit the full durable
story: tracing (per-job JSONL traces for `@replayable` agents),
retries with backoff, dead-letters, and replay. Schedule arguments
must be literals — the manifest is a durable artifact evaluated at
fire time, so computation belongs in the target agent.

Both runners poll the queue, lease jobs, compile the supplied source
to resolve agent bodies, execute them with the configured concurrency,
and handle retries and DLQ. `--source` is required: a production
runner without compiled source would mark jobs `succeeded`
without doing any work — a silent durable-state lie. For test-mode job
lifecycle without executing agent bodies, use `corvid jobs run-one`.

## Configuring retries, idempotency, and concurrency

Retry policy, idempotency keys, and concurrency limits are runtime
configuration, not source-level attributes. They attach to a job at
enqueue time (via the host API) or at the queue level (via `corvid
jobs limit`).

```sh
# Set queue-wide concurrency.
corvid jobs limit set --scope global --max-leased=4

# Inspect current limits.
corvid jobs limit list
```

The idempotency key is per-enqueue: when two enqueue calls share a
non-null key, exactly one row exists in the queue (enforced by a
partial UNIQUE INDEX at the SQL layer; see "Idempotency under
concurrency" below). Retry budget is per-enqueue too — the runner
escalates to the dead-letter queue when the budget is exhausted.

> Source-level `@retry(...)`, `@idempotency(...)`, and `await_approval`
> keyword surfaces are post-v1.0 ergonomic improvements; the runtime
> behaviour they would surface is already shipped through the CLI +
> host API.

## Operations

```sh
corvid jobs schedule list             # list durable cron schedules + last fire
corvid jobs inspect --job <id>              # one job + its operational metadata
corvid jobs retry --job <id>                # requeue a terminal or delayed job
corvid jobs cancel --job <id>               # cancel a job
corvid jobs export-trace --job <id>         # redacted JSON trace for one job
corvid jobs pause                     # pause leasing new work
corvid jobs resume                    # resume leasing work
corvid jobs drain                     # pause + release active leases
corvid jobs dlq                       # inspect terminally failed jobs
corvid jobs checkpoint list --job <id>      # durable step checkpoints for a job
corvid jobs loop usage --job <id>     # bounded agent-loop usage for one job
```

`corvid jobs explain <id>` (AI-assisted root-cause from typed trace)
and `corvid jobs dlq triage` (AI-assisted DLQ pattern clustering)
are launch-readiness items — they land alongside the v1.0 launch
artifacts. The trace + DLQ surfaces both ship today; only the
AI-helper layer is the deferred bit.

## Approval-wait

For agents that include an `approve` step, the runner pauses the
job at the approve boundary and routes it to the approval queue.
`corvid jobs approvals` lists the jobs waiting, and `corvid jobs
approval decide --decision approve|deny` resolves one.

```sh
corvid jobs wait-approval --approval-id <approval> --approval-expires-ms <ms> --approval-reason "<why>"   # lease + pause the next job until a person decides
corvid jobs approvals                       # list jobs paused on approval
corvid jobs approval decide --job <id> --approval-id <approval> --decision approve --actor <you>   # the runner resumes it
corvid jobs approval decide --job <id> --approval-id <approval> --decision deny --actor <you>      # terminal
```

The approval lives in the same `approve` flow the language already
ships for interactive agents — there is one approval story, not two.
Expired approvals (timeout configured at enqueue) transition the job
to a terminal state.

## Idempotency under concurrency

The 4-concurrent-worker idempotency test
(`crates/corvid-runtime/tests/durability_corpus.rs::t38l_d1_four_workers_collapse_to_one_row`)
is the canonical contract: 100 jobs sharing one idempotency key
processed by 4 workers simultaneously result in exactly one running
(enforced at the SQL layer by a partial UNIQUE INDEX on the queue
table). Build your jobs assuming this guarantee.

## Crash recovery

```sh
# kill -9 the worker process mid-step
# restart `corvid jobs run --source app.cor`
# the job's lease expires, the next worker takes the lease, the run
# resumes from the last step checkpoint
```

The crash-recovery integration test
(`crates/corvid-runtime/tests/durability_corpus.rs::t38l_d3_checkpoints_survive_unclean_shutdown`)
asserts the property using a runtime-drop surrogate for SIGKILL;
the literal subprocess-SIGKILL test is a post-v1.0 hardening item.

## DST cron correctness

`chrono-tz` is the timezone backend. Spring-forward at `02:30
America/New_York`: a cron that fires at `02:30` on the spring-forward
day fires according to the documented `fire_once_on_recovery` policy.
Fall-back at `01:30`: fires exactly once, not twice. Both properties
are tested in
`crates/corvid-runtime/tests/durability_corpus.rs::t38l_d2_dst_*`.

## Replay quarantine

A job that ran in production produced a typed trace. `corvid jobs replay
--source <path>.cor --job <job_id>` reproduces the run from the trace
through the same queue runtime that recorded it. During the replay the
runtime quarantines every side-effect surface — LLM adapter calls
refuse with `QuarantineViolation { surface: "llm", .. }`, outbound HTTP
refuses with `"http"`, application store writes refuse with `"store"`,
and file writes refuse with `"io"`. Recorded calls substitute from the
trace; unrecorded ones fail closed. The durable queue uses raw SQLite
and the trace writer uses its own writer, so queue-internal bookkeeping
and trace recording are unaffected. See guarantee
`jobs.replayable_side_effects` (RuntimeChecked).

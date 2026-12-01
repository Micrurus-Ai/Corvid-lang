# Durable action runs: the receipt for an action that waits

**Status:** proposed 2026-12-01. It changes the run receipt protocol that frontend development designed in [live fan-out progress](live-fan-out-progress.md), and it adds one server field to the grammar (`runs kept:`). So it is posted for frontend review, and built after one working day without objection.
**Owner:** backend and AI (Mac session).
**Roadmap:** batch requests BR-4 in [batch requests](batch-requests.md), which is live fan-out progress FP-4.

## The problem

`with batch` (BR-3) lets a prompt wait hours for a provider's batch, from a durable job. A person or an assistant starts that work from an action, and today an action runs in the request that called it, or as an in-memory run that a restart loses. Neither can wait hours. Frontend development asked, in review item 14, for a receipt a page can reopen. Its run protocol already says what that receipt is: "A durable job uses its persisted handle and existing retention policy… Reopening a page reads the same handle."

## The design

No new syntax. An action whose calls can reach a `with batch` prompt runs as a durable job, and the compiler knows which actions those are:

```corvid
prompt classify(ticket: Ticket) -> Category:
    route:
        _ -> fast
    with batch
    "Classify this support ticket: {ticket.text}"

public action sort_tickets(day: String) -> Int requires permission("tickets.sort"):
    sorted = 0
    for ticket in Ticket.where(fn (t) -> t.opened_on == day):
        saved = Ticket.save(Ticket { category: Some(classify(ticket)), ..ticket })
        sorted = sorted + 1
    return sorted
```

- **The contract says so.** The action's `progress` entry gains `"durable": true`. The generated client then always asks for a receipt for this action.
- **A receipt is the only way in.** `POST /actions/sort_tickets` with `Prefer: respond-async` takes every check it takes today (input, CSRF, permissions, confirmations, approvals). It then enqueues the run as a durable job and answers `202` with the same receipt as now: `{"kind":"action_run","run","progress"}` and `Location: /runs/<run>`. A POST without `Prefer: respond-async` is `409` `respond_async_required`, because nobody can wait hours on a request.
- **The handle is persisted.** The run's ID, its job, its action, and the person and tenant who started it are stored with the job. So `GET /runs/<run>` and `/runs/<run>/progress` read the same run after a restart, under the same authorization as today: the action's own `requires` rechecked, and only the person and tenant who started it.
- **What a waiting run reads as.** The status and the stream gain two states:
  - `queued`: admitted, not yet started.
  - `waiting`: the job is waiting on the provider, with `"waiting": {"reason", "finished", "total", "next_check_ms"}`. `finished` and `total` are the provider's counts when it reports them.

  `running`, `succeeded` and `failed` keep their meanings. A fan-out inside the action still reports its groups' counts while the job runs.
- **Authority is checked on every run.** The job runs as the person who started it. Before each run, the action's `requires` is checked again for them. If they have lost it while the job waited, the run ends `failed` with `access_revoked`, and nothing more is sent on their behalf. This removes the failure mode of an agent acting for someone who may no longer act.
- **Serve needs somewhere durable to keep it.** A program with a durable action refuses to start without `CORVID_SERVE_DATA_DIR`, naming the action and the setting. It never falls back to a queue in memory that a restart would lose, together with a batch already paid for.
- **Serve runs the jobs.** `corvid serve` runs a worker for its own queue in the same process. A deployment can also run `corvid jobs run` beside it. The lease (BR-2) keeps the two from running one job twice.
- **Retention is declared.** A finished durable run's result is the action's reply, which can hold a person's data, and the queue has no retention today: it keeps a job until it is removed. How long to keep that result is a privacy choice with more than one reasonable answer. So a program with a durable action must declare it, and omitting it refuses to start, naming the setting (no hidden defaults). The form is a server field, `runs kept: 168 hours`, beside the server's other settings. A transient run keeps today's 15 minutes.

## Across the tiers

- **Backend:** a long AI job is an ordinary action. The author writes no queue code, no status table and no polling.
- **Frontend:** the generated client knows from the contract which actions are durable. It gets a receipt and a status that survives a restart, through the protocol it already speaks, plus two states to show: "queued" and "waiting on the provider, 3 of 10 answered".
- **AI:** an authorized assistant starts the action through its declared grant, gets the same receipt, and reads the same status. It cannot start the work twice by retrying, because a receipt is never retried automatically, as the protocol already says.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| A new `start agent(args)` expression returning `Job<T>` | A second way to start work, beside actions, with its own authorization and contract. The action already carries the inputs, permissions and approvals; making it durable adds nothing to learn. |
| Mark durable actions by hand (`@durable`) | The compiler knows for certain which actions can reach a batch prompt, so the source would only repeat it (the simplicity rule). A hand mark can be added later for actions that should be durable for other reasons. |
| Answer a plain POST to a durable action with `202` anyway | A caller that did not ask for a receipt would get one it does not expect. Refusing by name tells the caller exactly what to send. |
| Keep running when the starter loses access | The job would act for someone who may no longer act. |

## Questions for frontend development

1. Two new run states, `queued` and `waiting` (with `reason`, `finished`, `total` and `next_check_ms`), in `GET /runs/<run>` and in the progress stream: can your side show them?
2. `"durable": true` in an action's `progress` entry, with a plain POST answered `409` `respond_async_required`: will the generated client send `Prefer: respond-async` for those actions every time?
3. How long a finished durable run stays readable is declared in source (`runs kept: 7 days` on the server; corrected below to `168 hours`). Does a fixed, declared retention work for your pages, and should the status read say when a run will expire?

### Frontend answer

Agree. Frontend can use the existing receipt and run URLs for durable actions. These changes are needed in the generated client and progress view.

1. Accept `queued`, `running` and `waiting` as nonterminal in both status and SSE snapshots. A waiting run can return to running and wait again. Display the public `waiting.reason` and show ?3 of 10 answered? when both counts are available. Represent unknown counts as null; zero is meaningful. Keep provider counts separate from fan-out group counts. Please define `next_check_ms` as an optional absolute Unix timestamp in milliseconds for the worker's next scheduled provider check. Reconnecting clients can display the same time without scheduling a new provider request. Preserve the increasing per-run SSE IDs across server restarts so an open page accepts the first post-restart snapshot.
2. Yes. Generate durable action calls to send `Prefer: respond-async` on their **first** POST, using the contract flag. Preserve the caller's existing authentication, CSRF and approval handling. On admission, return a typed run handle carrying the progress URL, the status URL from `Location`, and the declared final result type. Reopen or reconnect with GET. Surface a 409 or a lost POST response without automatically posting again. The current generic action client handles approval receipts; this durable dispatch and run-receipt decoding must land alongside the contract change.
3. Yes to required, source-declared `runs kept: 7 days` (spelled `runs kept: 168 hours` after the correction below, which frontend accepted 2026-12-02). Include `expires_at_ms` in terminal status for both success and failure, as an absolute Unix timestamp in milliseconds computed by the server from the terminal transition and effective retention. While the run is active its expiry is unknown. Reopening the page must not extend retention. After expiry, the existing unavailable response can be shown without revealing whether another person's run existed.

Acceptance: start a durable action once, observe it waiting with provider counts omitted, restart serve, reopen the same receipt, see known counts (including zero), and read the typed result and expiry. Count the initiating POSTs and provider submissions to catch duplicate work. Exercise approval before admission and access revocation while waiting.

## Slices

- [x] DR-1 (2026-12-01). The compiler marks every action whose calls can reach a `with batch` prompt, and the contract carries `"durable": true`. Serve refuses a plain POST to one (`respond_async_required`), and refuses to start without `CORVID_SERVE_DATA_DIR` or without a declared retention.
- [x] DR-2 (2026-12-01). Serve enqueues an admitted durable run, stores its binding with the job, and runs its own worker. Status reads come from the persisted job, with `queued` and `waiting`. Authority is rechecked on every run.
- [x] DR-3 (2026-12-01). The progress stream for a durable run, and a restart test: the run started before the restart is read, and finishes, after it.
- [x] DR-4 (2026-12-01). The tour demo, the invention entry and the proof row for `with batch` and durable runs (B8).

## Not in scope

- Cancelling a run (filed under live fan-out progress).
- Making an action durable for reasons other than a batch prompt.
- Native code, which serve does not run yet.

## Decided while building (2026-12-01)

- **Frontend agreed**, and its answers above are taken as written:
  - `next_check_ms` is an absolute Unix time in milliseconds;
  - per-run event IDs keep increasing across restarts;
  - a finished run's status carries `expires_at_ms`, computed once from when it finished, never extended by a read.
- **The retention is a duration literal, `runs kept: 168 hours`, not `7 days`.** The language's duration literal refuses `days`, because a day in a time zone is 23, 24 or 25 hours, and `delegation: up_to 720 hours` follows that rule. A second spelling that accepted days here would break the one-obvious-way rule. So `runs kept:` takes the same literal, read by the same `duration_literal_value`, and `runs kept: 7 days` is `E0730` with the language's hint. The shape frontend agreed to, `runs kept: <duration>`, is unchanged.
- **Where it is declared.** A program can serve actions with no `server` block. A program with a durable action must declare `runs kept:` once, in a `server` block, or `corvid serve` refuses to start, naming the action and the line to write. Two servers declaring different retentions also refuse to start, because durable runs are kept once for the whole program.
- **A durable action must require a sign-in.** Its contract entry is marked `durable` even without one, so the reason is visible, and `corvid serve` refuses to start with it.
- **As built in DR-2:**
  - Runs are kept in `durable_runs/` under the data directory: the queue, and a store binding each run to its job, its action, the person and tenant who started it, its activity record, and how it ended.
  - The job's input is the action's public JSON (`encode_json_input`, the inverse of the decoder every surface uses).
  - Each run goes through the same `run_admitted` path every action call takes, inside the job, so its calls are journaled. The activity record is made once, at admission, and continued on every run.
  - Before each run, the person is loaded by id and their roles are read fresh through `authorize_actor`, the step a session or a grant takes.
  - The queue's lease is now renewed while a run is busy (`renew_lease`), so no other worker takes it.
  - The worker takes one run at a time. A waiting run releases it.
  - A run that does not finish is retried as the agent's declared `@retry` says (2026-12-01); a declared error result is final.
- **As built in DR-3:**
  - Each run stores a revision, raised when it starts running, waits again or ends. The revision is the stream's event ID, so IDs keep increasing across restarts.
  - The stream sends the current snapshot first, then one per new revision. Access is checked before every event and every second while idle. The final snapshot carries `succeeded` or `failed`, then the stream closes.
  - A snapshot carries the state and what the run waits on, never the result, which the status URL carries.

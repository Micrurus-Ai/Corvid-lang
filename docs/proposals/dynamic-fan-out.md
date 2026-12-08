# Dynamic fan-out (B46, launch track step 8)

**Status:** FO-1, FO-2 and FO-3 built 2026-11-29; FO-4 (native code) built 2026-12-06 as native parallel arms NP-4. Proposed 2026-11-28. It adds statement grammar shared with the frontend, so it is posted for frontend review (item 11 of [the review brief](frontend-review-2026-11-27.md)) and built after one working day without objection.
**Owner:** backend and AI (Claude Code, Windows session).
**Roadmap:** [launch track](../backend-ai-roadmap.md#v020-the-launch-launch-track-decided-by-the-owner-2026-11-28) step 8.

## The problem

`parallel:` runs a fixed set of named calls at once. An AI app usually needs the other shape: summarize every document a person uploaded, score every lead, check every clause. The count is known only at run time. Today that is a `for` loop that runs one call at a time, or hand-built batching. Python's `asyncio.gather` and JavaScript's `Promise.all` start everything at once, with no limit, no budget and no record of order, so a list of 5,000 becomes 5,000 simultaneous model calls.

## The design

```corvid
agent summarize_all(docs: List<Document>) -> List<Summary> uses llm @budget($2.00):
    summaries = parallel for doc in docs, at most 8:
        summarize(doc)
    return summaries
```

- **`parallel for x in list, at most N:`** runs the body for every item, at most `N` at a time, and gives the results as a `List` in the input's order, whatever order they finished in. The body's last expression is each item's result.
- **The limit is written.** How many calls may run at once is a cost and load choice, so `at most N` is required, with `N` from 1 to 256. There is no default. `N` may be a name, not only a literal.
- **Failure.** Each item that fails fails the whole statement, reported as the first failure in input order, as `parallel:` does today. The other running items are cancelled cooperatively, and their effects follow `parallel:`'s existing rules: a committed write completes. To keep going past a failure, the body uses `try ... else`, so each item's fallback is written next to it.
- **Budgets.** (As built: under `@budget` the worst case is the most items times one item's, checked when the program is checked, as for a `for` loop, so a budgeted fan-out runs over a list literal, a bounded `range` or a query ending in `.take(N)`. A list of unknown length is refused in a budgeted agent, and the run-time check below remains as the second half.) The statement's worst-case cost is the body's worst case times the number of items, which is known only at run time. `@budget` therefore checks before starting: if the list's length times the body's worst case exceeds what is left of the budget, the statement refuses to start, with an error naming both numbers. It never starts work it may not be able to pay for, and it never stops halfway because the money ran out. A list whose length is refined (`docs: List<Document> where docs.length() <= 100`) gets a static check instead.
- **Replay.** Each item's calls are recorded under its index, so a replay serves item 3's answers to item 3 whatever order the items finish in, and reproduces the result exactly.
- **The trace and lineage** show one `fan-out` span with a child per item, in input order, with each item's cost and time. That is the record `corvid graph` (B47) draws.

## Three tiers

- **Backend:** bounded concurrency, budget checked before start, replay by index.
- **Frontend:** a long fan-out inside an action reports progress as items finish (a later slice, with frontend development's progress events), so the UI can show "12 of 40" instead of a spinner.
- **AI:** an assistant calling an action that fans out pays for, and is approved for, the whole statement up front; it cannot set the limit, because the limit is in the source.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| `docs.map_parallel(fn (d) -> summarize(d), 8)` | Builtin methods are pure so replay stays deterministic, and this calls models and agents. A statement makes the effects visible where they happen. |
| A default limit, such as 10 | How hard to hit a provider and how fast to spend is a consequential choice; the source writes it. |
| Results in finishing order | The next line almost always pairs results with inputs. Input order removes that bookkeeping and keeps replay exact. |
| Keep going past failures by default | A silent partial result is the failure mode this replaces. `try ... else` in the body says, per item, what a failure becomes. |
| `for doc in docs, 8 at a time:` | Reads well, but hides that the items run concurrently; `parallel` is the word Corvid already uses for that. |

## Question for frontend development

1. `parallel for <name> in <expr>, at most <expr>:` begins a statement whose block's last expression is each item's value. Does your side parse statements inside agent and action bodies, and is this form safe for it?

## Decided while building (2026-11-29)

- **The body is one expression.** `parallel:` already allows only a call in each arm, so that concurrent work cannot assign the same outer local. A fan-out body with statements would have the same race. With one expression per item there is nothing shared to assign. An item that needs several steps puts them in an agent, as a `parallel:` arm does, and `try ... else` still fits on the line. This is a subset of the reviewed grammar, so the frontend's parser needs no change.

  ```corvid
  summaries = parallel for doc in docs, at most 8:
      try summarize(doc) else Summary.unavailable(doc.id)
  ```

- **The interpreter reuses `parallel:`'s runner.** Each item runs as an arm, with its own buffered trace flushed in input order, sequential replay, and cancellation that lets an item past a non-reversible step finish. So a fan-out and a `parallel:` block behave the same way on failure and in replay.
- **The trace and lineage (FO-3).** The group and each item write their own records, and lineage reads them; nothing is inferred from timing.
  - The VM records `parallel.scheduled` when a fan-out or `parallel:` block starts. The record says which form it is (`fan_out` or `block`), its label and its limit.
  - Each item writes `parallel.branch.started` and `parallel.branch.finished` into its own trace buffer. The finished record holds the outcome and what the item spent.
  - Buffers flush in input order, so an item's steps sit between its two records, with the times they happened.
  - `parallel.outcomes` closes the group. It now carries each item's cost too.
  - The four names live in `corvid_runtime::parallel_events`, which the VM, replay and lineage share.
  - Lineage draws a `parallel` span named as the source reads (`parallel for doc`), with a `parallel_branch` child per item in input order. Each item's steps sit under its branch.
  - An item that a failure stopped, or kept from starting, is `cancelled`. This is a new status. `corvid observe explain` never names a cancelled item as the cause, and OTel leaves its status unset, because the sibling that failed carries the error.
  - A trace written before FO-3 still shows a branch per item, taken from `parallel.outcomes`.
  - `parallel:` blocks get the same record, labelled `parallel`.
- **Cost on a branch.** A lineage span's `cost_usd` is its own spend, and `corvid observe list` adds them up. So a branch's `cost_usd` stays zero, and the model calls under it carry theirs. What the whole item spent is in its `parallel.branch.finished` record. That figure is model spend. A tool's declared cost is its worst case for `@budget`, checked before the run, never charged as if it were spent.
- **Order.** Built ahead of launch steps 4 and 7 (the flagship demo and visible agent activity), which wait on their paired frontend work. Frontend development agreed this grammar on 2026-11-28.

## Slices

- [x] FO-1. Built 2026-11-29. Grammar and checking: the statement, the required limit (1 to 256), the result list's type, refusal inside `atomic:`, and the budget rule.
- [x] FO-2. Built 2026-11-29, through `parallel:`'s runner (`interp/parallel_arms.rs`), with the limit added. The interpreter: bounded concurrency, input-ordered results, cooperative cancellation, the before-start budget check, per-item recording and replay.
- [x] FO-3. Built 2026-11-29. The trace and lineage span, for fan-outs and `parallel:` blocks alike. The tour demo shipped with FO-2.
- [ ] FO-3b. Progress for the UI: an action that fans out reports "12 of 40" as items finish. Frontend development designed the protocol on 2026-11-30 in [live fan-out progress](live-fan-out-progress.md). A caller sends `Prefer: respond-async` on the ordinary action POST and gets a 202 receipt with a run handle. Progress arrives as whole-snapshot SSE events, with per-group counts and nested groups by parent. A status URL gives the result, and both reads are authorized and rechecked on reconnect. Backend owns the observer, the receipt and the authorized reads. Backend slices:
  - [x] FP-1. Built 2026-11-30: `corvid_runtime::run_progress::RunProgress`, which a watched run's `Runtime` carries (`with_run_progress`). `ArmGroup` reports schedule, branch start, branch end and the join to it, on both tiers. Original plan: a live observer on the shared group lifecycle (`parallel_group`). It sees each group when scheduled (a group id, its parent group and index, the label, the total), each branch when it starts and ends, and the join. It reconciles at the join, so every index ends exactly once, cancellations before start included. A `RunProgress` reducer turns those observations into numbered snapshots, delivered coalesced and bounded, never under an execution lock. The interpreter and native code both drive `ArmGroup`, so both report the same way. Tests from Rust and the VM: counts advance before the join, out-of-order finishes, nested and repeated groups, zero items, cancellation before start.
  - [x] FP-2. Built 2026-11-30, as specified in [live fan-out progress](live-fan-out-progress.md#backend-as-built-2026-11-30), including the contract's `progress` field. Original plan: the action run receipt in `corvid serve`. `Prefer: respond-async` on an action POST passes validation, CSRF, permissions, confirmations and approvals as today. Once execution is admitted, the run handle is allocated before dispatch, and the action answers 202 with `{"kind":"action_run","run","progress"}` and `Location` set to the status URL. `GET /runs/<run>` gives the state and, at the end, the declared result or the public failure. It is authorized against the actor, tenant and delegation, and private and not cached. The application contract advertises progress support per action, as a contract change shared with frontend development. A transient run is kept in memory for a stated retention.
  - [x] FP-3. Built 2026-11-30. Proof: `cargo test -p corvid-cli --test serve_action_runs`. Original plan: the progress stream, `GET /runs/<run>/progress` as `text/event-stream`. It takes the snapshot and registers the subscriber atomically, and sends the current snapshot at once, on reconnect too. IDs increase per run, and slow clients skip intermediate snapshots. A final snapshot carries the run's state (`succeeded`, `failed` or `cancelled`), then the stream closes. Authorization is rechecked on reconnect, and delivery ends when the session expires or is revoked, even while idle. Labels and counts only: no names, payloads, costs or traces.
  - [ ] Cancelling a whole run. Today a run ends `succeeded` or `failed`. Stronger: an authorized `POST /runs/<run>/cancel` that cancels every branch not past an irreversible step, through the group gates, and ends the run `cancelled`. Filed 2026-11-30 by FP-2.
  - [ ] FP-4. Durable jobs: a run inside a durable job keeps its persisted handle and retention, so a page reopened after a restart reads the same run. This is the receipt frontend asked for in review item 14 (`with batch`).
  - [x] FP-5. Native parity, at the runner. Done 2026-12-06: a native fan-out reports through the same `ArmGroup` as the interpreter's. Proof: `a_native_fan_out_reports_its_items_as_they_finish` (the compiled group runner, with the first of three items held open under `at most 2`: a watcher sees the group labelled `parallel for lead`, two of three finished and one running, before the join closes it with three).
  - [ ] A compiled server does not serve action runs. The receipt, the status read and the progress stream (FP-2, FP-3) live in `corvid serve`, which runs actions on the interpreter, so nothing outside a compiled binary can watch its fan-out yet. Stronger: the compiled server answers `Prefer: respond-async` with the same receipt and serves `/runs/<run>` and its progress stream from the `RunProgress` the runner already reports to. It belongs with compiled served streams (NS-6), which wait on the same frontend review. Filed 2026-12-06 by FP-5.
  Frontend then verifies, against FP-1 to FP-3, that the count advances while work is still running.
- [x] FO-4. Native code, built 2026-12-06 as NP-4. Designed in [native parallel arms](native-parallel-arms.md): native `parallel:` blocks and fan-outs share one coroutine runner on the native thread, and slice NP-4 there is this slice.

## Non-scope

- Streaming results as they finish, as a `Stream`, is a later slice.
- Fanning out across machines.

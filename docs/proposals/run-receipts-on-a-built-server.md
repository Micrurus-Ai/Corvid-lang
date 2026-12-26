# Run receipts on a built server

Status: proposed 2026-12-25. This is the built server's half of [live fan-out progress](live-fan-out-progress.md) and [cancelling a run](cancel-a-run.md), which `corvid serve` already runs. Nothing a page or an assistant sends or reads changes: the protocol is the one `corvid serve` speaks, and no answer under `corvid serve` changes. Roadmap: the "run receipts" item left open under [native callers](native-callers.md) on the [backend and AI roadmap](../backend-ai-roadmap.md).

## The problem

A page calls a long action with `Prefer: respond-async`, gets a receipt, and follows the run:

```text
POST /actions/summarize          Prefer: respond-async
202 {"kind":"action_run","run":"r7Q…","progress":"/runs/r7Q…/progress"}

GET  /runs/r7Q…                  state, group counts, and at the end the result
GET  /runs/r7Q…/progress         Server-Sent Events, one snapshot per change
POST /runs/r7Q…/cancel           stop it
```

Under `corvid serve` this works. A built server answers the same POST with `501 run_receipts_not_built`. So the same program behaves one way under `corvid serve` and another once it is built: a page written against the contract breaks when its program is built, and an assistant that follows long runs cannot use a built program at all. Under rule 21 the feature is not done until the built server runs it too.

## How a built server runs a request today

The generated server matches the route. Then it starts the program's route runner as a process, feeds it the request (credentials on the first line of its standard input, then the body), and relays its answer. The runner does every check `corvid serve` does (input, CSRF, the action's policy, assistant grants) through the one runtime copy of those checks. It also announces its run on standard error with `RUN_LINE`. The server holds no policy of its own: the program, with its policy, lives in the runner.

## The design

A receipt run is the same runner process, admitted and then left running while the server answers.

1. **Admission.** The runner already receives `respond_async` in its credentials line. When every check has passed, and the action is not durable (see below), it writes one new line on standard error, `ADMITTED_LINE {"actor":"…","tenant":"…"}`, and goes on to run the action. When the server reads that line, it allocates the run's ID, stores the run, and answers `202` with the receipt.
   - A runner that ends before admitting is answered as today. So every refusal (`400`, `401`, `403`, `415`, `422`, CSRF) keeps the answer it has now.
   - An action that runs without a sign-in is refused `400 respond_async_needs_sign_in` by the runner, in the words `corvid serve` uses, because a run is bound to the person who starts it.
2. **The run's record in the server.** The server keeps, in memory: the run's ID, the action, the starter's actor and tenant, a watch channel holding the latest progress snapshot, the result once the run has ended, and the runner's standard input. As under `corvid serve`, a restart loses the run, and a finished run stays readable for the same retention.
3. **Progress.** The runner gives the run a `corvid_runtime::run_progress::RunProgress`, the type `corvid serve` uses, so a built program's fan-out reports to it exactly as the interpreter's does. Each snapshot is written as one `PROGRESS_LINE {json}` on standard error. The server keeps the latest one. `GET /runs/<run>/progress` serves the snapshots: the current one first, then one per change, then the final one, after which the stream closes.
4. **The result.** When the runner exits, its answer becomes the run's `result` through the functions `corvid serve` uses: `kept_answer` for a reply, and `streamed_result` for a stream. Its end state comes from `run_progress::RunState`, or from `StreamEnded::run_state` for a stream.
5. **Reading and cancelling are authorized afresh.** Each read must check the reader against the action's own policy. The policy lives in the runner, so the server asks a runner:
   - It starts the runner in a check mode: the route's index, `CORVID_RUN_CHECK=read` or `=cancel`, and the reader's credentials line.
   - The runner runs the same check the call ran and exits with the actor and tenant, or with its refusal.
   - The server compares the answer with the starter's actor and tenant, and answers `404 unknown_run` on a mismatch, as `corvid serve` does.
   - The progress stream re-checks every second, as `corvid serve` does, so a revoked session ends delivery while the stream is idle.
6. **Cancel.** `POST /runs/<run>/cancel`, after the check, writes `cancel` on the run's standard input, which stays open after the body has been fed.
   - The runner's reader calls `RunProgress::request_cancel`, so the run's gate stops it at its next point of waiting with `StopCause` "the person who started the run stopped it".
   - The run ends `cancelled` with the result `corvid serve` gives (`cancelled_result`, status 499).
   - *As built (slice 3):* the server sends the body's length (`body_length`) on the call's first line, so the runner reads the body by it and goes on reading lines; the input is held open only then, and a call whose body streamed is refused by name. The run's gate is the gate of the program's own code too, so its next tool or model call stops; outside a parallel arm the program stops there, and `answer_stop` answers the cancelled result and records the person's stop. Native model calls did not ask any gate before this, even inside an arm whose sibling failed; they now ask it, as the interpreter's do.
   - Cancelling a finished run changes nothing.
7. **One copy of each shape.** The receipt's body, the status read's body, the snapshot event, the cancelled result, the retention, and the refusal codes and words move to `corvid_runtime`, where both servers call them. Today they are in `serve_cmd/action_runs.rs`. Their answers do not change, and a test holds them byte for byte.

### What stays refused, by name

- **A durable action** (one that can reach a `with batch` prompt) needs a durable queue in the built server. Its receipt keeps the refusal it has now, with words that name durable runs specifically. This widening goes on the list at the front of its section.
- **Following a streamed run's items live** (readiness 299) is not built under `corvid serve` either, and stays with that item.

## How native code runs it

The whole feature is the built server and the native runner. The interpreter's half is `corvid serve`, which already runs it. What both need is shared in `corvid_runtime`:

- `RunProgress`, `RunState` and `StopCause`;
- `kept_answer` and `streamed_result`;
- the shapes listed in item 7 of the design.

The runner already links all of these. The server gains a run table and four routes. Neither carries the interpreter.

## The three tiers

- **Backend:** one run protocol on both servers. A built program's fan-out reports through the same `RunProgress`, so a long job is observable and can be stopped once deployed, not only in development.
- **Interface:** a page's progress view and Cancel button work unchanged after `corvid build`. The page reads the same contract and the same URLs.
- **AI:** an assistant acting for a person can start a long action on a deployed program, follow it, and stop it when the person says "never mind", through the declared action and its grant. The grant is checked on every read, as under `corvid serve`.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Check reads in the server with a copy of the action's policy | A second copy of authorization, the drift the single-source rule forbids. The server holds no policy today, and should not start. |
| Ask the running run's own runner to authorize readers | It runs as the starter, and mixing another caller's credentials into a running run blurs whose authority the process holds. A check runner has one caller and ends. |
| Keep refusing receipts on built servers | Breaks rule 21. A page and an assistant written against the contract would break when their program is built. |
| A separate progress socket or file per run | Standard error already carries the runner's lines (`RUN_LINE`, `ACTIVITY_LINE`). One more line keeps one channel and one reader. |

**The cost of a check per read.** A read starts a process. The progress stream re-checks once a second for each open stream. Slice 2 measures what one check costs on the built server, using the release build, several runs, and the machine and date recorded. If the measurement is too high for a page with many open streams, the stronger form is a long-lived check runner per server that answers checks over a pipe. That is the same check, not a copy, and it is noted here in case it is needed.

## Slices

1. **Receipt and status read.** Admission line, run table, `202` receipt, and `GET /runs/<run>` with the result. Progress and cancel are refused by name until slices 2 and 3. Test: one program on both servers, comparing the receipt's shape, the status read while running and after the end, and a refused reader's `404`.
2. **Progress.** `PROGRESS_LINE`, the SSE route, the per-second re-check, and the measurement above. Test: one fan-out program on both servers, comparing the sequence of snapshots and the final state.
3. **Cancel.** The stdin `cancel` line and the cancelled result. Test: cancelling a waiting run on both servers gives the same `cancelled` result, the same record at `/__activity`, and the same log line. *Built 2026-12-25 (`a_run_is_cancelled_alike_on_both_servers`). The log line is not compared: the built server logs the runner's stop line, which says the person stopped the run in the interpreter's words, and `corvid serve` logs its own line.*
4. **A streamed action's run.** It ends with its stream, through `streamed_result`. Test: the three ends (completed, failed and cancelled), on both servers. *Built 2026-12-26. The server reads the stream's events as the runner writes them and never holds the stream whole. It keeps the items up to the limit a run keeps, in `corvid_runtime::streamed_result`'s words and limits, which the generated server is filled from. A runner that stops before its stream opens is answered as any run is. Once the stream opens, the run ends as the stream did, however the runner exits. Completed and failed are compared in `a_run_receipt_is_given_alike_on_both_servers`, cancelled in `a_run_is_cancelled_alike_on_both_servers`: the result, the record and the prompts never sent all match. Two native weaknesses were found on the way and fixed: a stream's body did not run inside its run's gate, so a cancel never reached its calls, and a body its gate stopped ended the stream as completed. The rule for a stream its person stopped is now one function in the runtime (`StreamEnded::stopped_by_person`, `Execution::stream_ended`), which both servers record by. The log line is not compared, for the reason slice 3 gives.*

**A call with an `Idempotency-Key`.** *Built 2026-12-26.* `corvid serve` keeps a keyed call's receipt as its answer, so a retry is given that receipt again and starts no second run. On a built server the runner now admits the key (and refuses a key on a streamed action) before it says the run is admitted. The admission carries the call to keep, and the server keeps the `202` receipt through the store `corvid serve` keeps (`keep_answer`). Held in `a_run_receipt_is_given_alike_on_both_servers`: the receipt, its retry, the retry's `Idempotent-Replayed: true`, and a key on a streamed action, each alike.

Out of scope: durable runs on a built server (filed), and following items live (299).

## Stability

[What may change](../stability.md) applies to a response a program gets. Today a built server answers `501 run_receipts_not_built` here; after this change it answers as `corvid serve` does. Turning a refusal into the documented behavior is not a breaking change. The error code `run_receipts_not_built` is kept only for durable actions, with its meaning narrowed in the error reference.

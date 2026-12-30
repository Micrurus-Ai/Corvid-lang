# corvid serve ends a request at its declared time limit

Readiness 412, `corvid serve`'s half of slice 2 of [a request's time limit is declared](../docs/proposals/a-request-time-limit-is-declared.md). Stacked on the pull request that adds the grammar, and held with it until the built server keeps the limit too.

**What changed.** A request past its `timeout:` is answered `504 request_timeout` at the limit. Its program is stopped between two steps, and its run and its call's record say it failed, with the sentence the caller read. A streamed answer is held to the limit for its first item and for each wait after it. A program that declares no limit runs exactly as before, on the code it ran on before.

**How a run is really stopped.** Before this, the only ways to end a run were dropping its future (a caller who left) and a gate asked before each tool call (a cancelled run). Neither ends a loop that calls nothing: it never returns to the async runtime, so nothing outside it can act. So the limit is kept in three places, all reading one clock (`corvid_runtime::request_stop`, over `request_limit::RequestClock`):

1. *Between two statements, and before a lambda's body,* the interpreter asks whether the request is late and stops with an error. This ends work that never waits. It also gives way to other work every 10 ms, so a busy loop no longer keeps its thread from everyone else.
2. *In the place of a call to the world outside.* A model or tool call that has not answered is dropped and the stop takes its place, so it passes up through the program, and an open `atomic` rolls back and says so in the trace.
3. *Around the whole run,* for a wait anywhere else (a lock, a pool, a slow rollback). What it waited for is dropped.

The caller's side is `serve_cmd/time_limit.rs`. A limited request runs on its own task, and the connection waits for it until the limit and one second more, the second a built server gives its runner. A run ends itself within a step, so its caller is almost always answered at the limit, with the record already written. When it is in one long step that cannot be cut short (one huge sort), the caller is answered after that second without it, the server's log says so, and the task ends after that step and writes the same record then. A caller who leaves still ends the work, as before.

**The questions this had to answer.**

- *Does a `try` see it?* No. The stop is its own kind of error and never an outage, so `try ... timeout`, `on error retry` and `else` pass it on. Nothing of the program runs after it.
- *`atomic`.* It rolls back. A block whose last step ended past the limit is not committed either, because its caller is told the request did not finish. A commit that has already begun finishes whole (`RequestStop::finishes_whole`), and the stop comes right after it: cut off part way, nobody could say whether Postgres made it. That request is answered `504` with the block's writes kept.
- *The activity entry.* It ends `failed` with the sentence, written by the same line that writes every other failure. What the run spent before the stop is charged, as for any failed run. A model call dropped while it waited has no known cost, as when a `try ... timeout` drops one.
- *The trace.* The last event is the run's end, `ok: false` with the sentence, after the last step that finished. A run past its limit is recorded late however its program ended, so it is never both completed and late. One exception: a request that reached an `approve` in time is waiting for a person, and stays so.
- *Sending the run on.* A run goes to the declared collector when it ends, not when its caller is answered.
- *`Idempotency-Key`.* As after a `500` from the handler: the answer is kept, and a retry gets the kept `504`, marked as a replay. The action does not run a second time.
- *The same request already running.* One that waits for its twin to reach an approval is held to its own limit while it waits. It ran nothing, so its run records `request.refused` with the `504`.
- *A page.* A browser's form, posted to a route or to an action, and a page a person opens, get the sentence in a page, through the code that shows every other failure.
- *An assistant.* `/mcp` returns a tool error whose text is the sentence.
- *A page's live socket.* An action sent through it goes through the same call, so it is held to its limit and answered `504` in its frame. The socket itself and its subscriptions are not requests and are not limited; `live` declares no `timeout:`.
- *An approved request.* Its run starts with the whole limit again. If it passes it, the reviewer reads the sentence as the reason the run failed.
- *A streamed answer whose status is sent.* It ends as a stream that fails half way does: `event: failed`, with the same code and sentence. The clock stops while an item is being sent, so a caller who reads slowly never makes a request late.
- *A run receipt.* `Prefer: respond-async` is answered `202` at once, and the run goes on with no limit, as does a durable run.
- *`runs at once`* counts durable runs, which this does not touch.

**Three tiers.** The interface shows the sentence in a page, the backend rolls back and records, and an assistant reads a typed failure, all from the one line.

**Found and made stronger.**

- *An `atomic` block on Postgres dropped where it waited* (its caller left) gave its connection back to the pool with the transaction still open, so the next request could run inside it. A block's connection now goes back only after its commit or rollback succeeded; otherwise it is closed, which rolls the block back.
- *A streamed answer's run was sent to the collector as the stream started,* without its end. It is now sent when the stream ends.

**Tested (Linux).** Before the change, 8 of the 12 tests of `a_request_past_its_time_limit_is_ended_on_both_servers` failed (the server never answered within 20 seconds); the 4 that hold what must not change passed. After it, all 12 pass on `corvid serve`.
- `serve_request_traces` 8. Its new test, that a streamed run is sent with its end, fails with the export as it was.
- New unit tests: the clock and the stop (`corvid-runtime`), each way a busy run goes on and that it gives way (`corvid-vm`), and a caller answered while one long step goes on (`corvid-cli`, whose unit tests pass, 469).
- Existing suites that go through the same code: an action's stream, a streamed action's record, retried calls, a caller that left, a cancelled run, run receipts, approvals in several steps, two servers and one approval, refused requests, the assistant endpoint, `try ... timeout` on both engines, failure pages, `serve_smoke` 35, and the book's snippets.
- `cargo check --workspace --tests`.

**Not tested.** The Postgres fix against a real Postgres (no server on this machine; the change is read, and the tests that use one run where `CORVID_TEST_POSTGRES_URL` is set). macOS and Windows locally. A late action through a real browser's live socket: it takes the same call every action takes, and only that call is tested. More busy requests than processors in single steps that cannot be cut short: each such step holds a thread until it ends, and with every thread held no request is answered, as before.

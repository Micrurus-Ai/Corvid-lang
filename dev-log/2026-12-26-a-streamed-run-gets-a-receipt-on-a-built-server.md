# A streamed action's run gets a receipt on a built server

Slice 4 of [run receipts on a built server](../docs/proposals/run-receipts-on-a-built-server.md), readiness 431.

## What changed

- The route runner no longer refuses `Prefer: respond-async` for an action that answers a stream. It admits the run as it admits any other.
- The built server sends such a call down its receipt path instead of relaying the stream. Its runner's events are heard as they come (`runs::StreamHeard`), never held whole. The items are kept up to the limit a run keeps, in `corvid_runtime::streamed_result`'s words and limit, which the generated server is filled from, along with the stream's event names (`route_stream_events`).
- A runner that stops before its stream opens is answered as any run is. Once the stream opens, the run ends as the stream did: `succeeded` on `completed`, `failed` on `failed` or with no end heard, and `cancelled` with status 499 when its person asked to stop it.
- "The stream ended without saying how" is one constant in the runtime (`streamed_result::STREAM_ENDED_UNSAID`), used by `corvid serve` and the built server. Its words are unchanged.

## Weaknesses found and fixed

- **A native stream's body ignored its run's cancel.** The body runs as a coroutine with the machinery of a parallel arm, and an arm swaps in its own gate, which was none. So a person's cancel never reached a model or tool call inside the stream: on the built server the second prompt was still sent. Now the body runs inside the gate of the code that opens the stream (`generator_stream::GeneratorStream::new`), as on the interpreter.
- **A stopped stream body ended the stream as completed.** A body its gate stopped unwinds by a held cancellation, which `Arm::ended` does not report as an outage, so the stream said `completed`. Now the reader stops at that point as the call would have outside the stream (`arm_scheduler::stop_call`, made `pub(crate)`).
  A stream let go before its end unwinds from a cancellation of its own, which is never raised in its reader, so only a body its gate stopped stops its reader. The first version missed this, and `a_stream_fan_out_whose_source_fails_partway_is_caught_by_a_try` caught it.
- **The rule for a stream its person stopped was serve's own.** It is now `StreamEnded::stopped_by_person` and `Execution::stream_ended` in the runtime, which `corvid serve` and the built runner both record by. The built runner had recorded such a stream as `failed`.

## Decisions

- The server reads the stream's events itself rather than having the runner write the result. The runner already writes the stream the relay path reads, so one format serves both paths, and the result's words come from the runtime's constants.
- A failed stream's result status is 200, as under `corvid serve`, whose stream had opened with 200.

## Tested

- `a_run_receipt_is_given_alike_on_both_servers`: a stream that completes and one that fails after its first item, read to their ends, match `corvid serve`. It failed before (the built server refused with 501).
- `a_run_is_cancelled_alike_on_both_servers`: a streamed run cancelled while its first prompt waits matches `corvid serve` in its cancel answer, its end, its result, the prompts never sent, and the person's record. It failed before at each of the three steps above.
- Also run: runtime lib (1111), driver lib (333), codegen parity (484), driver `native_prompt_streams` (24), and the CLI suites `an_actions_stream_is_sent_alike_on_both_servers`, `serve_action_runs`, `native_routes` and `build_server`.

## Not tested

- The built server's log line for a cancelled stream, which is not compared (as in slice 3).
- A stream opened inside a `parallel:` arm whose sibling fails. It now runs inside that arm's gate, but no test holds it.
- Windows and Linux.

# A media answer or a redirect ends its run in a built server's trace

Two review findings from when built servers learned media answers and redirects. A built server ended the process as it sent a route's media answer (`-> image png`), its refusal of the wrong format (`500 media_response_format`), or a page that moves the browser on (`303`). The process ended before the generated code wrote the run's end (`emit_trace_run_completed`), so the trace had a start and no end. `corvid serve` records an end for each of these, and replay needs it.

## What changed

`corvid_route_answered` now ends the run's trace just before it sends an answer that ends the process. It records the handler's result, encoded the same way the generated code records it: the export the generated code calls (`corvid_json_encode_recorded`) and this path share one function, `typed_json::recorded_text`. A run's end is written only once (`RUN_ENDED`), so the generated code's own end, if it ever runs afterwards, adds nothing. Review found that recording success before the answer is claimed lets a request's limit pass between the two. The stop then answers 504, but its failed end is not written, because the run already ended. So the answer is claimed through the deadline gate (`request_deadline::answer_or_wait`) first, as every other answer is, and a stop that came first wins both the answer and the trace.

## Why not return from the answer and let the generated code end the run

The server reads an answer envelope from the runner's exit status (`ANSWER_EXIT`). To return instead, the generated `main` would have to choose its exit status from the runtime. That is a second way to end a run, next to `end_process`, for two answers that the runtime already finishes. Ending the trace at the one place both answers pass keeps a single exit path.

## Tested

On macOS:
- New `a_media_answer_or_a_redirect_ends_its_run_on_both_servers`. It sends a media answer, a refused media answer and a redirect to `corvid serve` and to the built server. Each run must end exactly once, succeed and record its result, and the two servers must agree. Without the runtime change the built server's trace for `/picture` has four events and no end; with it the test passes.
- `a_media_answer_is_sent_alike_on_both_servers`, `a_built_server_sends_every_page_script`, `an_html_route_refuses_with_its_status_on_both_servers`, the runtime's library tests and `cargo check --workspace --all-targets`.

## Not tested

- The race between a request's limit and the claim, which needs the limit to pass between two calls a few instructions apart. The claim's order is the one every other answer uses.
- Windows and Linux, which CI runs.

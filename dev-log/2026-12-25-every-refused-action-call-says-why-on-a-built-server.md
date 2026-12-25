# Every refused action call says why on a built server

Market-readiness items 411 and 427, the built server's half. The `corvid serve` half of 411 is #1324.

## What was wrong

- **411.** A built server recorded a refused action call in its run only when the refusal was a 400 for its input (`answer_refused_text`). Other refusals answered inside the call's run through the envelope recorded nothing:
  - the two 415s for a media type no action reads;
  - the refusals of a keyed call: 400 `retries_need_sign_in` and `invalid_idempotency_key`, 422 `idempotency_key_reused`, and 409 `retry_in_progress`.

  `corvid serve` records every one of them as `request.refused`.
- **427.** A keyed call to an action that answers a stream was refused with 400 and no `Corvid-Run` header, where `corvid serve` names the run. The built server's stream path answered a refusal before its first event without reading the run the runner had announced.

## What changed

- `route_runner_exports::answer_refused_envelope(status, body)` records the refusal in the run when `status` is a 4xx and the run was announced, then answers the envelope. A 5xx, such as a store that failed, is answered without a record, as `corvid serve` answers it. `record_refusal` is the one place both this and `answer_refused_text` record through.
- The 415s in `action_endpoint_exports::input` and the refusals in `retried_call_exports::admit` answer through it.
- The generated server's stream path (`server_render.rs`) reads the announced run after a refusal and names it in `Corvid-Run`, as every other answer does.

## Tested

- `a_refused_request_is_a_run_on_both_servers.rs`, with `NOT_YET_RECORDED_BY_A_BUILT_SERVER` and `BUILT_ANSWER_NAMES_NO_RUN` emptied: all 4 tests pass, run against #1324's serve half merged locally. Without this change, `every_refused_action_call_says_why_in_its_run` fails.
- The suites listed in the pull request.

## Not done

- 431: `Prefer: respond-async` on a built server is answered 501 `run_receipts_not_built` inside the run. That is the missing run-receipt feature on built servers, not a refusal to record, so it stays open as its own slice.

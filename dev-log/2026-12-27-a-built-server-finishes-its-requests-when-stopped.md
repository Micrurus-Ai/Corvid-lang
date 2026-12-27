# A built server finishes its requests when it is stopped

Readiness 410.

## What changed

- A built server listens for SIGINT and SIGTERM whatever it keeps. When one arrives, it stops taking connections and finishes the requests in flight. Before, it listened only when told to keep nothing, and then gave requests 10 seconds; with a data directory the signal's default action killed it mid-request.
- The deadline and the words are one copy, in `corvid_runtime::server_stop`: `DRAIN_SECONDS` (30), `DRAINING` and `deadline_passed()`. `corvid serve` reads them in place of its own literals, which Desktop agreed to, and what it does and says is unchanged. The built server's source has them written in when it is built, since it does not link the runtime.
- 30 seconds, not the built server's earlier 10: one rule for both servers, and `corvid serve`'s was the one people already deploy.

## Decisions

- Desktop asked for the sentence to come from one function, not only the number. It also asked for a test of a request still running at the deadline, and for the record such a call leaves to be checked. Both servers leave it `pending`, even after a restart. As Desktop asked, that is filed (424), not fixed here.
- The test of the deadline sets `CORVID_HANDLER_TIMEOUT_MS` high on the built server. Its 30-second handler limit would otherwise end the call at the same moment as the deadline. That limit is 412.

## Tested

- `a_stopped_server_finishes_its_requests`, which runs both servers:
  - `a_server_stopped_mid_request_finishes_it_on_both_servers`: SIGTERM while a model call takes two seconds. The request answers `200` and the server exits 0. It failed on the built server before the change: no answer, killed by the signal.
  - `a_request_past_the_deadline_is_ended_alike_on_both_servers`: a call longer than the deadline. Both give no answer, exit 0, and say the same two sentences, and the call's record after a restart is the same.
- `a_built_server_can_be_told_to_keep_nothing` (3), `serve_smoke` (35), `a_built_server_starts_as_corvid_serve_does` (2), `built_server_live` (2), driver lib (358).

## Not tested

- Windows: the test sends SIGTERM and runs on Unix only. A built server on Windows listens for Ctrl-C as before.

## Found

- 424: a call cut off at the deadline stays `pending` in its record on both servers, also after a restart.
- 426: a caller that goes away from an action leaves `pending` on `corvid serve` and `failed` on a built server, after its handler limit. Found because the test helper's 20-second read limit first made the caller leave.

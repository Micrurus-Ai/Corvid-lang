# A server declares how long a request may run

This page is the record the next release's notes copy under "What is new". It is not a release's notes by itself.

## What is new

### A request's time limit is declared in the program

A server writes `timeout: 30s`, or `timeout: none` for no limit, and a route or an action may write its own as its first line. A request past its limit is answered `504` with `{"error": "request_timeout", "detail": "this request did not finish within its 30-second limit"}` on both servers. The Application Contract and the OpenAPI description carry each limit.

A built server's runner stops itself at the limit: its run is recorded as failed with the sentence, an action's call too, and an open `atomic:` block commits nothing. `CORVID_HANDLER_TIMEOUT_MS` is named with a warning when a server starts with it set; it is read only for a server that declares no limit, and not after 2027-06-30.

## What changes in a correct program

A server without `timeout:` is warned about (W0704) and behaves as before: `corvid serve` sets no limit, and a built server keeps `CORVID_HANDLER_TIMEOUT_MS`. In a release on or after 2027-06-30 it stops compiling. `corvid upgrade apply .` writes `timeout: 30s`, the limit a built server already kept; under `corvid serve` that is a new limit, so review it, or write `timeout: none`.

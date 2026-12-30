# A refused redirect is not retried

Found while holding readiness 609's cases through a route on both servers. A connector that declares `retry: 2` and `redirects: same_host` sent its request three times when the provider redirected it to another host. Each attempt was refused in the same words, and the provider saw the request three times. Both servers did the same, so no comparison of the two would have caught it.

## The cause

The HTTP client knows a refusal is final (`AttemptFailure::refused`): a redirect the declared policy forbids, one that would change a request's method, too many hops. The connector dispatcher drives a connector's retries itself, so its rate limit admits each attempt. But it got the client's failure as a plain `RuntimeError` and retried every one.

## What changed

- `HttpClient::send_telling` returns a failure with whether sending again could help: the client's own rule, said once. `send_observed` is it without that answer, for every other caller.
- The dispatcher stops at a final failure. A refused redirect is sent once, and the call fails with the same words as before.

No answer changes, on either server or engine: the refusal is the same refusal. What changes is that the provider is not asked again.

## Tested

- New: `crates/corvid-cli/tests/a_routes_outgoing_http_answers_alike_on_both_servers.rs`. Through a route on `corvid serve` and on a built server, it covers:
  - a redirect within the host followed, and one to another host refused, under `same_host`;
  - a provider that fails twice and answers on `retry: 2`;
  - a provider that never answers within an operation's `timeout: 1s`;
  - a typed body posted to a URL.
  Each case gives the same status, body and requests on both servers. Without the change it failed: the refused redirect reached the provider three times. It passes with the change.
- `corvid-runtime --lib`, and every connector and outgoing-HTTP test in `corvid-cli` and `corvid-driver` (`connector_modes`).

## Readiness

This also closes the part of 609 that held these cases through a route on both servers. The list will say so when it is next changed.

# A connector's redirects and retries are held alike on both engines

Readiness 609, part. A built program's outgoing HTTP was already held alike on both engines for a `GET` to a URL known at run time, a redirect under `redirects: allowed_hosts` and `never`, a `POST` body, a declared timeout and an HTTPS provider with its own certificate authority. Two of the open cases had no test comparing the engines: `redirects: same_host` and a connector's `retry:`.

## What changed

Tests only; no behavior changed.

- `a_redirect_is_followed_alike_on_both_engines` now also runs `redirects: same_host`. A redirect within the host is followed. A redirect to another host is refused, even one `[http] allow` names, in the same words on both engines.
- New: `a_failed_request_is_retried_alike_on_both_engines`. A connector declaring `retry: 2` asks a provider that answers 503 three times on both engines. When the third answer is 200 the value is the same on both. When every answer is 503 the run fails in the same words.

## Tested

Both tests pass. With `retry: 1` declared, the retry test fails: the two engines are given different answers by the shared provider, so it notices when they differ.

## Still open on 609

The same cases through a route on `corvid serve` and on a built server. That part will be noted on the readiness item when the list is next changed.

# Outgoing HTTP is proved alike in a built program and a built server

An interop audit found two paths for outgoing HTTP in built programs that no test ran. Each now has one test that runs the same program both ways and compares what each gives. Tests only: no runtime, driver or compiler code changed, so no release note.

## What the tests hold

- `crates/corvid-cli/tests/a_url_known_at_run_time_is_fetched_alike_on_both_engines.rs`: a connector with `hosts: allowed_hosts` and `GET url`, run by `corvid run --target interpreter` and `corvid run --target native` with the URL as the entry agent's argument. Four cases, each compared between the engines (exit, what was printed, the refusal's lines, and what reached the provider):
  - an allowed host is reached: `200 <p>ok</p>`, one `GET http://api.example.com/status` sent;
  - a host outside `[http] allow` is refused, naming the host, with nothing sent;
  - with no `[http] allow`, the run fails closed, naming `[http] allow`, with nothing sent;
  - `http://127.0.0.1:<port>/status`, with `127.0.0.1` and `localhost` in the allow list, is refused by the structural SSRF block, with nothing sent.
- `crates/corvid-cli/tests/a_route_that_calls_a_connector_answers_alike_on_both_servers.rs`: three routes calling a `hosts: allowed_hosts` connector, on `corvid serve` and on the server `corvid build --target=server` makes. Compared between the servers: each route's status and body (a fetched page, 200; an unlisted host, 500; a private address mapped by `on failure` to a typed error, 200), what reached the provider, and the request's run in its trace, event for event (without times, run ids and the provider's `date` header).

## How a loopback provider is reached without a loopback allowance

There is no test-only allowance for loopback in the runtime, and none was added: `HttpEgressPolicy::check` refuses a private, loopback or link-local host by the URL's host, always. The existing tests reach a loopback provider under a public name: in-process tests with `reqwest`'s `resolve`, subprocess tests (both new ones) with `HTTP_PROXY` pointing at a loopback proxy. The policy sees `api.example.com`; the private-address case asks for `127.0.0.1` itself, which stays refused.

## Findings

Both engines and both servers agreed on every case. The only difference found was the native build's progress line (`↻ building this program's native binary; later runs reuse it`) on stderr, which says which engine ran and is left out of the comparison, as the interpreter's fallback line is.

## Tested

In WSL, shared target:

- `cargo test -p corvid-cli --test a_route_that_calls_a_connector_answers_alike_on_both_servers`: `test result: ok. 1 passed` (152.59s).
- `cargo test -p corvid-cli --test a_url_known_at_run_time_is_fetched_alike_on_both_engines`: first run failed only on the build progress line above; after leaving it out, see the pull request for the result line.

## Not tested

- Windows and macOS: the tests ran on Linux only; CI runs them on its platforms (`full-ci`).
- HTTPS to a provider: both tests use plain HTTP through a proxy; TLS on the native side is not exercised here.
- Redirects (`redirects: allowed_hosts`), `POST` with a body to a run-time URL, timeouts and the circuit breaker on the native side: not in these tests.
- `docs/reference/what-works-today.md`'s HTTP row was not changed: it is added by #1410, which has not merged.

# Redirects, posts and timeouts are proved alike in a built program

Readiness item 609 (filed in #1418): a built program's outgoing HTTP had no test for a redirect, a `POST` body to a URL known at run time, a declared timeout, or HTTPS. Each of the first three now has one test that runs the same program with `corvid run --target interpreter` and `corvid run --target native` against one loopback provider and compares what each gives. Tests only: no runtime, driver or compiler code changed, so no release note. This branch is cut from #1417's branch, which had not merged; `main` will be merged in, never rebased.

## What the tests hold

All three reach the provider as #1417's test does: a loopback HTTP proxy, named by `HTTP_PROXY`, so the egress policy sees `api.example.com` and nothing in the runtime lets a loopback address through. The proxy, the run and the reading of what a run said now live in one place, `crates/corvid-cli/tests/outgoing_http/mod.rs`, and #1417's test uses it too. The proxy now keeps each request's headers and body, and can hold a connection without answering.

- `a_redirect_is_followed_alike_on_both_engines.rs`, three cases, each compared (exit, what was printed, the refusal from "tool `…` failed:" on, the request lines the provider received):
  - `redirects: allowed_hosts`, a 302 to `files.example.com`, which `[http] allow` names: followed, `200 moved here`, two requests sent;
  - `redirects: allowed_hosts`, a 302 to `elsewhere.example.net`, which it does not name: refused, naming the host, one request sent;
  - `redirects: never`, the same 302 as the first: not followed, the call fails with "provider returned HTTP 302", one request sent.
- `a_typed_body_is_posted_alike_on_both_engines.rs`: `POST url body message` with a two-field record to a URL given as the entry agent's argument. Both print `7` from the provider's `{"id":7}`, with the same stderr; the provider receives the same request line, the same body bytes (`{"text":"hello, world","count":3}` read as JSON) and the same headers, sorted, from each.
- `a_declared_timeout_bounds_a_request_alike_on_both_engines.rs`: an operation's `timeout: 1s` under a connector's `timeout: 30s`, to a provider that never answers. Both fail with "GET `http://api.example.com/slow` did not finish within its declared timeout of 1s", both sent the one request, and each run ends in under 10 seconds (the built program timed on a second run, which reuses the binary).

## Findings

- **The engines agreed on every value, every request sent and every refusal's sentence** in the three new tests. No engine difference was found, so nothing is `#[ignore]`d here.
- **The framing difference #1417 found holds for these failures too**: a built program writes `corvid: `fetch`: tool `…` failed: ...` with no place in the source where the interpreter writes `error: tool `…` failed: ...` and the call's place. #1417's ignored test, `a_refused_request_is_reported_in_the_same_lines_on_both_engines`, holds it; it is the native session's area (`ffi_bridge/typed_json.rs`).
- **A failure names one of three tools.** A refused request is `tool `http` failed`, a timeout `tool `std.http` failed` and a provider's status the operation will not take `tool `fetch` failed` (the operation's name). The same on both engines, but a reader sees three names for one connector call. Not changed here; worth one name.
- **No way to trust a private certificate authority for outgoing HTTPS.** The runtime's `reqwest` is built with `rustls-tls`, which trusts only the compiled-in web roots (`webpki-roots`). Nothing adds a root: no `add_root_certificate` call in any crate, no `SSL_CERT_FILE` or similar setting read, no `[http]` key. So HTTPS cannot be tested against a local provider with a test authority without a test-only bypass, and none was added. It is also a gap for users: a company whose internal APIs use its own authority cannot call them from Corvid. Stronger: a declared setting, such as `[http] trust = ["certs/company-ca.pem"]` in `corvid.toml` and its environment form for a built server, read by the one place that builds the HTTP client, on both engines; then the HTTPS test this item asks for, verifying a trusted certificate and refusing an untrusted one on both.
- **A timed run counted the runtime library's build.** `corvid_test_paths::linked_test_tools_staticlib()` runs `cargo build -p corvid-test-tools --release` on its first call, which the first version of the timeout test made inside the interpreter's timed run (10.07s for a 1s timeout). `run_on_both` now calls it before starting either clock. A probe by hand measured the interpreter at 1.03 to 1.14s against a silent provider.

## Tested

In WSL, shared target, Linux:

- `cargo test --no-fail-fast -p corvid-cli` with the four test files, one run:
  - `a_declared_timeout_bounds_a_request_alike_on_both_engines`: `test result: ok. 1 passed; 0 failed; 0 ignored` (14.67s).
  - `a_redirect_is_followed_alike_on_both_engines`: `test result: ok. 1 passed; 0 failed; 0 ignored` (9.13s).
  - `a_typed_body_is_posted_alike_on_both_engines`: `test result: ok. 1 passed; 0 failed; 0 ignored` (6.19s).
  - `a_url_known_at_run_time_is_fetched_alike_on_both_engines`, now on the shared module: `test result: ok. 1 passed; 0 failed; 1 ignored` (28.98s).
- Earlier runs failed on the tests' own mistakes, fixed before this one: the refusal was read only after "tool `http` failed:" (a timeout and a refused status name another tool), the `redirects: never` case expected a value where both engines fail, and the timed run counted the library build.

## Not tested

- HTTPS on either engine: see the finding above.
- Windows and macOS: Linux only here; CI runs them on its platforms (`full-ci`).
- A redirect under `redirects: same_host`, retries and the circuit breaker on the native side.
- A built server (`corvid build --target=server`) with these three cases: only `corvid run` on both engines.

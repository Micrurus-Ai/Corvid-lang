# A built server's guards do what they say

[Proposal](../docs/proposals/a-built-servers-guards-do-what-they-say.md).

A built server read two settings that promised protection and gave none. `CORVID_REQUIRE_AUTH=1` checked only that a request had an `Authorization: Bearer` header, so any token was let in. `CORVID_RATE_LIMIT_REQUESTS=N` counted requests for the server's whole life and answered `429` to everyone after `N`, until a restart. Neither was in the reference, a guide or `corvid doctor`; one test held the broken behaviour.

## What was decided

Both are removed, and a server started with either refuses to start, naming it, saying what it did and what to do instead.

- **`CORVID_REQUIRE_AUTH`** is not made real, because `requires` on a route or action already says who may call it, in source, checked on both servers against a real session or grant, and published in the contract. A whole-server gate in the environment is a second spelling the compiler cannot see, needs a list of exceptions nobody declared (sign-in routes, `/healthz`, webhooks), and has no credential to verify in a program without an `identity` block.
- **`CORVID_RATE_LIMIT_REQUESTS`** is not patched into a window, because a rate limit is an access and cost policy and belongs in source, per caller, on both servers. That is new shared grammar and its own work, filed on the backend and AI roadmap. The broken counter does not wait for it.
- **It refuses for any value that is not empty**, `0` and `false` included. The old code read `CORVID_REQUIRE_AUTH=yes` as off without a word; no spelling is silently ignored now.
- **It is a refusal, not a warning period.** The stability page's rule for a removed flag does not apply: neither setting was in the reference, and a setting that reports protection it does not give is the "mistake all along" a new refusal is for. It has its own release-notes record.
- **`corvid serve` refuses them too**, though it never read them: the sentences live once in `corvid_runtime::retired_settings`, the built server's template is rendered with them, and `corvid doctor` marks them.

## What changed in the built server's template

`crates/corvid-driver/src/build/server_render.rs`:

- `AppState` lost `require_auth`, `rate_limit_requests` and `rate_limit_seen`, and `serve()` no longer fills them.
- `backend_middleware` lost the bearer-prefix check (`401 auth_required`) and the counter (`429 rate_limited`). The CSRF check and the rest are as they were.
- The functions `require_auth()` and `rate_limit_requests()` are gone.
- `runtime_config_problems` no longer checks `CORVID_RATE_LIMIT_REQUESTS` as a number, and adds one line for each retired setting that is set.
- Two rendered constants, `RETIRED_SETTINGS` and `CANNOT_START`, come from `corvid_runtime::retired_settings`; `validate_runtime_config` uses `CANNOT_START` for the sentence it already said.

## Found on the way

- A built server stops a handler after 30 seconds nobody declared (`CORVID_HANDLER_TIMEOUT_MS`), and `corvid serve` has no such limit; `CORVID_MAX_REQUESTS` is a built server's alone too. Behaviour unchanged here; filed on the backend and AI roadmap beside the rate limit.

## Tested

See the pull request for the result lines.

- `corvid_runtime::retired_settings` (4 tests): a set name is its one line, `0` and `false` are named, unset and empty are not, no line shows a value.
- `build_server::build_server_emits_runnable_local_http_binary`: a built server started with each setting does not start, names it, says what it did and what to do, and does not show the value; both at once, beside a wrong `CORVID_PORT`, are one refusal with each named once. Before the change this failed: the server started.
- `build_server::corvid_serve_refuses_a_setting_that_protected_nothing`: `corvid serve` refuses each in the same words. Before the change it started.
- `doctor::doctor_marks_a_setting_no_server_reads`.

## Not tested

- Windows and macOS: the template and the check are the same there, and CI runs them.

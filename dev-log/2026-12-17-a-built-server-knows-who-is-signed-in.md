# A built server knows who is signed in on a public page

**Date:** 2026-12-17. Slice 2 of [a public page knows who is signed in](../docs/proposals/a-public-page-knows-who-is-signed-in.md); slice 1, `corvid serve`, the checker and the shared `route_policy::optional_session`, is Desktop's (#813).

## What was built

- **The runner** (`route_runner_exports.rs`): an open route in a program that signs people in reads the session through `optional_session`, the step `corvid serve` takes, and `corvid_route_actor` hands the handler `null` for nobody, which an `Option<Caller>` decodes as `None`. `authorize` and the new `optional_caller` share one `checked_session`, which reads the CSRF secret, the session store and the cookies once for both checks.
- **The server** (`server_render.rs`) sends a route's credentials, and requires the session store and CSRF secret at start, by `RunnerPolicy::reads_a_session`: a route that requires a signed-in caller, or an open route in a program with an `identity` block. The runner reads the credentials by the same rule, so the two cannot disagree about the line ahead of the body.
- **Native code** counts a `Caller` as a counted value for the checked program, as it counts `JsonError`: `compile_to_object` lays it out as a record, so `Option<Caller>` is an option of a record. The refusal Desktop added in `route_main.rs` until this slice is lifted.

## Found and fixed

A built server sent every route with a policy, `requires anyone` included, through `enforce_session`. So it answered `401` to a signed-out visitor on an open route, where `corvid serve` lets them in, and refused to start without a session store for a program that signs nobody in. `a_built_server_that_signs_nobody_in_lets_everyone_through_its_open_routes` failed before this change (the server did not start) and passes after.

## Tested

- `native_routes.rs`, 22 passed, including `a_built_server_tells_an_open_route_who_is_signed_in_as_corvid_serve_does`: both servers asked signed out, signed in, and with a session and no CSRF token on a `POST`; the status and body match, and the built answers are the expected text. Both new tests failed before the change.
- `a_public_page_knows_who_is_signed_in.rs`, 5 passed: its refusal test now holds that the page builds.
- `corvid-codegen-cl --lib` 69, `corvid-driver` native ability 57, `corvid-runtime --lib` 792, the corpus (diverges only on the deliberate fixture), `cargo check --workspace --all-targets` with no warnings. macOS, cargo 1.98.

## Not tested

- An action that says `requires anyone` still takes no caller, on both servers; nothing here changes it.
- Linux and Windows, which CI runs.

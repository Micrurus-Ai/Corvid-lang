# A built server sets the session cookie as corvid serve does (readiness 669)

**What changed.** A built server reached over plain HTTP on this computer no longer marks its session cookie `Secure`. `corvid serve` already left the mark off there, because Safari never sends a `Secure` cookie back over plain HTTP, so signing in appeared to do nothing. The built server also prints the same note `corvid serve` prints as it starts, after its listening line. Reached any other way, with an `https` public address or on an address other machines can reach, both servers keep the mark.

**How.** The rule was in `corvid serve`'s own module. It moves, unchanged, to `corvid_runtime::sign_in::plain_http_here` (a refactor commit of its own). `leave_the_cookie_unmarked_here` is the one function both servers call. A built server decides in its runners, which build the sign-in context. So the server sets `CORVID_SERVER_LISTEN` to the address it was told to listen on, for every runner, at start and before any thread. A value left in the environment is overwritten and never decides it. The decision is taken once from configuration, never from a request, as under `corvid serve`. `listen_address()` is now the one place the built server reads `CORVID_HOST` and `CORVID_PORT`, for binding and for this.

**Found by** the AI testers on the nightly of 2026-12-27 (tester 4, with curl).

**Tested.**
- New `a_session_cookie_is_set_alike_on_both_servers` (2 tests). Both servers run with `--dev-sign-in`. The test signs in and out and compares every `set-cookie` header with values and times taken out, and checks the note each server prints. Over plain HTTP on this computer the cookie is not `Secure` on either server, and both say so. Behind an `https` public address it is `Secure` on both, and neither prints the note. The first test failed with the runner's rule skipped: the built server marked the cookie `Secure` and printed nothing.
- `serve_support` gained `serve_on_its_own_port_saying`, which keeps what a server prints before and after it listens. `serve_on_its_own_port` is unchanged for its callers.
- Still pass: `serve_dev_sign_in` 9, `act_remote` 1, `a_built_server_signs_in_for_development` 7, `a_built_server_starts_from_any_directory` 2 (it caught the note printed before the listening line, now after), `a_built_server_starts_as_corvid_serve_does` 2, `dev_sign_in_tenants_and_a_second_person` 3, runtime `sign_in` 47, `corvid` binary unit tests 457, the driver's `server_render` test.

**Not tested.** Safari itself. The test reads the header a browser is given, as the tester's curl did. No answer under `corvid serve` changes: it prints the same note through the moved constant.

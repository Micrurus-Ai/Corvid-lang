# A route that returns an error answers its status

Market readiness item 250, issue #1122 ([proposal](../docs/proposals/a-route-that-returns-an-error-answers-its-status.md)). A route declared `-> json Result<T, E>` that returned `Err(...)` was answered `200` with the error as its body, on both servers, while an action returning the same `Result` was answered `422`, or `409` for a conflict. Now the route is answered by the action's rule.

**What changed.**

- **`corvid serve`.** `serve_cmd/reply.rs::finish`, which writes the JSON answer of every route and every action, now sets the status from `corvid_runtime::action_status::of_returned_error` when the value is an `Err`. The action's own copy of that decision in `serve_cmd/actions.rs` is removed, so there is one place, not two. Whether a value is an `Err` is one helper, `reply::returned_an_error`, which looks under a `Grounded` mark; the action path and the approval path (`deciding_server.rs`) both call it, where each had matched `Value::ResultErr` itself and missed a grounded one.
- **A built server.** The code generator already read every handler's status with the same function (`returned_error_statuses`, keyed by agent). `route_main.rs` now passes it to `corvid_route_answered` too, which takes a seventh word, `error_status`. The runtime decides "is a declared error" and says the status (`corvid-returned-error: 422`) through two helpers in `action_endpoint_exports.rs`, `is_declared_error` and `say_returned_error`, which the action's answer also calls. The generated server already read that line for every run, so it needed no change. A held route's run now reports `returned_error` as `corvid serve`'s did.
- **A browser.** A browser asking for such an answer as a page reaches `browser_answers::failure_page`, shared by both servers. That page said only the status's words ("Unprocessable Entity") for a body with no `error` or `detail`; it now says the error's own words, by `returned_error_detail`, which an action's form page already used.

**Decided.**

- **One shape.** The body an action answers for an `Err` and the body a route answered were already the same public JSON of the `Result` (`{"tag":"err","err":...}`), from the same encoder. It stays as it is: changing the body as well would break every caller that reads `tag`, and the test now holds that the route's answer equals the action's for the same error.
- **The status is decided where the answer is written,** not by each kind of handler. That is why the change is in `finish` and not a second copy in `run_route.rs`.
- **Not done here: a variant's `@status(code)`.** The contract and OpenAPI advertise a status per variant of an error choice, and the generated clients read a non-`2xx` answer as a thrown `CorvidError`. Neither server answers `@status`, before or after this change, and neither OpenAPI nor the clients know `422`/`409` mean a typed `Err`. Filed as item 265, since the three must change together.
- **Stability.** This changes the status a correct program is answered with, so it has its own release-notes page (`docs/releases/next-a-route-that-returns-an-error-answers-its-status.md`), a paragraph under "Meaning" in [what may change](../docs/stability.md), and waits for the owner's approval in writing before it merges, as the action's change did.

**Three tiers.** The backend decides the status once from the declared type; the interface gets a status `fetch` reads and a page with the error's words; an assistant calling the route reads the refusal from the status as it does for an action.

**Found and filed.** 265 (above). Fixed on the way: a grounded `Err` was not seen as a returned error on `corvid serve`'s action and approval paths.

**Seen failing first.** With the source change reverted (the new test file kept), the new test failed on the old answer: "`corvid serve` on GET /spend/50 ... left: 200, right: 422". With it back, it passes.

**Tested.** On Linux (WSL), 2026-12-21, every result passing:

- The new `a_json_route_that_returns_an_error_answers_its_status_on_both_servers` (1): `Ok`, `Err` and a conflict from a path route, `Ok` and `Err` from a body route, and a route that cannot return an error, each compared on status, media type and body across the two servers; the route's `Err` against the action's for the same error on both; a browser's page on both.
- `native_routes` 30, `an_html_route_refuses_with_its_status_on_both_servers` 1, `serve_smoke` 35, `examples_gallery` notes tests 2, `serve_actions` 25, `serve_activity` 5, `two_servers_run_an_approved_request_once` 3, `a_refused_form_keeps_its_button_on_both_servers` 1, `browser_views` 5, the `corvid` binary's `serve_cmd` unit tests 41, `book_snippets_compile` 7.
- Libraries: corvid-runtime 892 (2 ignored, as before; with the new `a_failure_page_for_a_returned_error_says_the_error`), corvid-codegen-cl 72.
- `cargo check --workspace --tests` clean; `python3 scripts/launch_check.py --on-a-pull-request`: every gate passes.

One existing test held the old status: `serve_smoke`'s `served_outbound_http_obeys_deadlines_and_client_cancellation` expected `200` from the relay's `/wait` route, which returns `Err` when an upstream redirect is refused. It now expects `422`.

**Not tested.** A real browser was not driven; the page is held as text. The generated TypeScript client against such a route (its behaviour is described in the release notes; item 265). A grounded `Err` from a route or an action is not reached by a test. macOS and Windows were not run here; CI runs them.

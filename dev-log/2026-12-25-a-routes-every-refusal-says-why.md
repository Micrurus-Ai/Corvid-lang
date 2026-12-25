# A route's every refusal says why

Readiness item 429, serve's half. Follows #1306 (a refused request's run ends with
`request.refused`) and #1324 (every refusal of an action call records it). Decision recorded in
`docs/proposals/a-webhook-check-is-traced-alike.md`, "Every refusal of a route says why".

## What was wrong

#1324 made `run_route::refused_in_run` record any 4xx answer, but left the route's call site
checking for 400 only. So on `corvid serve` a route refusal other than a 400, given inside the
request's run, named the run in `Corvid-Run` and left it holding only `route.request`.

## Where each server answers a route's 413 and 415

Checked first, since the item assumed both were answered inside the run:

- **413, a body over the server's limit.** Not inside the run on either server. On serve, a
  route with a buffered body takes it through axum's `Bytes` reader, which answers 413 before
  `run_route` is called, so no run opens. A built server's front (`handle_app` in
  `crates/corvid-driver/src/build/server_render.rs`) answers it from the declared length before
  it matches a route, or from `read_body` before it starts the runner. Both agree: no run. This
  stays as it is. The limit is the server's, not the route's, and a built server applies it even to
  a path no route declares.
- **415, a form sent in another media type.** On serve it is answered in `answer_in_run`, inside
  the run, so the run was named but said nothing. A built server's front answers it before it
  starts the route's runner (`handle_app`, the `body_kind == "form"` check), so it names no run
  and records none.
- **An upload's refusals** (too large, a media type the format does not accept) are 400s from
  the shared `corvid_runtime::upload_reading` reader. Both servers answer them inside the run and
  recorded them already.

## What changed

- `run_route` sends every answer given before the handler started through `refused_in_run`.
  That function records only a 4xx, so the status check at the call site is gone. Today this adds
  the form's 415 on serve. A route and an action's call now end a refused run through one
  function with one rule.
- No answer changes, except one fix found on the way, in its own commit: serve answered a body
  too large in axum's own plain text, "Failed to buffer the request body: length limit exceeded",
  where a built server answers `{"error": "body_too_large", "detail": "request exceeds server
  body limit"}`. The status matched, but nothing a caller could match on did. `native_routes` checks
  only the status, so the difference went unseen. Serve's `refused_body` layer, which every request
  already passes through, now gives a plain-text 413 in the public failure body. That covers
  routes, actions, grants and the assistant endpoint in one place. A 413 that is already JSON, or
  a browser's page, is left as it is. The code and sentence are now
  `corvid_driver::request_limits::BODY_TOO_LARGE_ERROR` and `BODY_TOO_LARGE_DETAIL`. The built
  server's source (`build/server_render.rs`, the Mac session's) still writes them literally; the
  new test holds the two answers alike.

## Decisions

- **One rule at the call site, not a list of statuses.** `refused_in_run` already decides what a
  refusal is (any 4xx). A second check at the route's call site was a second copy of that
  decision, and it is what left the 415 out.
- **The 413 stays no run.** Making it a run on serve alone would split the servers. On both, it
  is refused before the request reaches a route. Not filed as a defect: both servers agree.

## Tests

`a_refused_request_is_a_run_on_both_servers.rs`, new `a_routes_every_refusal_says_why_in_its_run`:
a JSON route and a form route on both servers. It sends a body over the limit, a form sent as
JSON, and a good form. It checks:

- Serve answers 413 with no run named, 415 with its run named, and 200.
- The built server answers alike, except that its 415 names no run. `BUILT_ANSWERS_BEFORE_ITS_RUN`
  marks that as open.
- Serve's runs are the 415's run (`route.request`, then `request.refused {415,
  unsupported_media_type}`) and the good form's run. There is no run for the 413, and nothing
  that was sent appears.
- The built server's runs match, minus the run for anything in `BUILT_ANSWERS_BEFORE_ITS_RUN`.
  When Mac's half lands, the test fails until that list is emptied.

## Tested and not tested

Run in WSL (Linux).

- `a_routes_every_refusal_says_why_in_its_run` was seen failing twice, once for each fix, and
  then passing:
  - With neither fix, it failed on serve's 413 body (axum's plain text, not `body_too_large`).
  - With only the 413 fix, it failed on serve's runs: the 415's run held only `route.request`.
- Passing with both fixes, after merging `main`: all five tests of
  `a_refused_request_is_a_run_on_both_servers`, `native_routes` (30) and
  `a_body_too_large_is_answered_not_cut_off` (1).
- Not run: the rest of the `corvid-cli` suite (`serve_smoke` among them),
  `cargo check --workspace`, the corpus gate, macOS and Windows. CI runs them.
- The built half is not built here. It is the Mac session's, and the test marks it open.

## Found on the way

- Fixed: serve's 413 had no error code (above).
- Not filed, because both servers agree: a route's 413 is no run on either server. If it should
  become one, both servers move together.

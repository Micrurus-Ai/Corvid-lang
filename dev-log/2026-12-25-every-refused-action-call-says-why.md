# Every refused action call says why

Readiness item 411 (filed by this change). Follows #1305 (an action call's run opens before its
input is read) and #1306 (a refused request's run ends with `request.refused`). Decision recorded
in `docs/proposals/a-webhook-check-is-traced-alike.md`, "Every refusal of an action call says why".

## What was wrong

`corvid serve` recorded `request.refused` for an action call only where its input decoding
refused it with a 400. Every other refusal given inside the call's run named the run in
`Corvid-Run` but left the run holding only `route.request`: a 415 for a media type no action reads,
a plain call to a durable action (409), and every refusal of a keyed call (400, 409, 422). A person
looking up that run could not tell why it ended.

## What the built server does (read only; its files are the Mac session's)

- It records `request.refused` for the 400s its route runner answers through
  `answer_refused_text`: a refused input, retries not declared, a key on a stream.
- It records nothing for what it answers through `answer_envelope` inside the run: the 415s in
  `action_endpoint_exports::input`, and the store's refusals in `retried_call_exports::admit`
  (`retries_need_sign_in`, `invalid_idempotency_key`, `idempotency_key_reused`,
  `retry_in_progress`).
- It refuses to be built from a program with a durable action, so the 409 has no built half.
- Found by the new test: its refusal of a key on a stream records `request.refused` in the run,
  but its answer names no run in `Corvid-Run`, where serve's does.

## What changed

- `run_route::refused_in_run` is generalised: it records any 4xx answer (status and public code
  from the body actually sent, through `corvid_runtime::record_refused_request`), not only a 400.
- A route keeps recording only its 400s: its call site now checks for 400, so a route's 413 and
  415 stay as they were on both servers.
- `actions.rs` sends every refusal given in the call's run through one `refused_call`, which calls
  `refused_in_run` and names the run: the input's refusals (400, 415), the durable 409 on both the
  person's and the assistant's path, and each keyed-call refusal in `answered_once`. A kept answer
  given again is not wrapped. A store that failed answers 500, which `refused_in_run` does not
  record.
- What either server answers is unchanged.

## Decisions

- **Any 4xx, not a list of codes.** A refusal is a client error by definition; a 500 is the
  server's fault and a replayed answer is not a refusal. One rule keeps the next refusal added to
  the action path recorded without anyone remembering to.
- **Route refusals other than 400 stay out.** Recording a route's 413 or 415 on serve alone would
  make the two servers' traces differ with no test to hold it. Filed.

## Tests

`a_refused_request_is_a_run_on_both_servers.rs`:

- `every_refused_action_call_says_why_in_its_run` (new): seven calls to a signed-in program with
  `retries answered for:` on both servers. Answers must match. Serve's refused runs must each be
  `route.request` then `request.refused` with the status and code, with nothing sent. The built
  server's runs must match serve's, minus `request.refused` for the codes in
  `NOT_YET_RECORDED_BY_A_BUILT_SERVER`, which marks its open half; when Mac's half lands, the test
  fails until the list is emptied. `BUILT_ANSWER_NAMES_NO_RUN` marks the stream-key answer the
  same way.
- `a_plain_call_to_a_durable_action_says_why_in_its_run` (new, serve only, see above).

## Found on the way

- Filed (readiness list, unnumbered): a route's 413 and 415 refusals record no `request.refused`
  on either server.
- Filed: a built server's refusal of a keyed call to a streaming action names no run in
  `Corvid-Run`, though it records the run (serve names it).
- Filed: a built server's 501 `run_receipts_not_built` for `Prefer: respond-async` is given inside
  the run and records nothing; serve gives a receipt there, so there is nothing to match yet.

## Tested and not tested

Run in WSL (Linux).

- Both new tests were seen failing without the fix and passing with it. The keyed test failed
  because serve's refused runs had no `request.refused`; the durable test failed the same way.
- Passing with the fix: all four tests of `a_refused_request_is_a_run_on_both_servers`,
  `serve_actions` (25), `serve_request_traces` (7), `serve_retried_calls` (2), `serve_durable_runs`
  (15), `serve_action_runs` (11), `a_retried_call_is_answered_once_on_both_servers` (2),
  `serve_refusals_in_words` (3) and `an_actions_stream_is_sent_alike_on_both_servers` (1).
- Not sent by any test: a retry while the first call still runs (409). It takes the same path as
  the 422, but needs two calls to overlap. A durable call through an assistant's grant is not sent
  either.
- Not run: the rest of the `corvid-cli` suite, `cargo check --workspace`, the corpus gate, macOS
  and Windows. CI runs them.

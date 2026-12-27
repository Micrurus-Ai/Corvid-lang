# A built server gives run receipts

Slice 1 of `docs/proposals/run-receipts-on-a-built-server.md` (#1335). Readiness item 431 is
in part answered by it. Its first commit moved what a receipt and its reads say into
`corvid_runtime::run_receipts`, unchanged, so both servers say them from one copy.

## What was wrong

A built server answered every call with `Prefer: respond-async` with
`501 run_receipts_not_built`. Under `corvid serve` the same call gets a `202` receipt and is read
at `/runs/<run>`. So a page, or an assistant following a long run, stopped working once its
program was built.

## What changed

- **The runner admits the run.** When a call asking for a receipt has passed every check, the
  route runner writes `ADMITTED_LINE` on standard error and goes on to run the action. That line
  carries the run's new ID (`run_receipts::new_run_id`, which `corvid serve` now uses too) and
  the actor and tenant the run is bound to.
  - An action whose policy lets anyone in is refused `400 respond_async_needs_sign_in`, even for a
    person who happens to be signed in, as under `corvid serve`. The refusal is kept out of caches
    (`Cache-Control: private, no-store`).
- **The server keeps the run.** The generated server's new `runs` module
  (`run_receipts_template.rs`, filled by `run_receipts_render.rs` from the runtime's words) answers
  `202` with the receipt, `Location` and the run it announced in `Corvid-Run` when it reads that
  line. A call refused first is answered as before.
  - After admission, the run goes on past the handler's time, as a run with a receipt does under
    `corvid serve`.
  - When the runner ends, its output becomes the run's result: the status and body its reply
    would have carried, kept as `kept_answer` keeps them.
- **Reads are checked by the runner.** `GET /runs/<run>` starts the runner in a check mode
  (`RUN_CHECK_ENV`, `ffi_bridge/run_check_exports.rs`). It checks the reader as `corvid serve`
  does: through an assistant's grant that covers the action at any mode, or the action's policy
  for the session. The server compares the answer with who started the run.
  - A refusal by the policy is passed on (`401` with no sign-in).
  - Anyone else is answered `404 unknown_run`.
  - The server holds no policy of its own.

## Decided

- **The run's result is read in the `runs` module, not through the request's answer path.** That
  path counts and logs the request. Running a run's end through it would count the request
  twice, and a server started with a request limit would stop early. The rules for the result are
  the same as `corvid serve`'s: a declared error's status, a relayed envelope, a refusal, or a
  failure.
- **Narrowed, refused by name with `501 run_receipts_not_built`:**
  - a receipt for an action that answers a stream (slice 4);
  - a receipt for a call with an `Idempotency-Key`: the store keeps a call's final answer, and a
    receipt answered once per key is not built yet.

  The progress stream, cancel, and fan-out counts in the status read are slices 2 and 3. Until
  then the status read's `groups` is empty.
- **The proposal's cancel channel changes.** The runner reads its standard input to the end, so
  slice 3 cannot send `cancel` there. Another channel is chosen when cancel is built.

## Tested

- `a_run_receipt_is_given_alike_on_both_servers` runs one program on `corvid serve` and as a built
  server and compares eight calls, the run's ID aside:
  - the receipt;
  - the run read to its end;
  - another person's read, and a read with no sign-in;
  - a run no one started;
  - a run that returned its declared error;
  - an action anyone may call, signed in and signed out.

  It also holds the two refusals that are not built yet. Before this change the built server
  answered the first call `501`, so the test fails without it.
- Unit tests: `run_receipts` (5); `run_receipts_render` (the template is filled, and
  an answer not kept is said in the runtime's words).
- `native_routes` (29 tests; the one test that held the old `501` for a plain action is removed,
  because the new test holds what replaced it); `serve_action_runs` (11); `serve_durable_runs`
  (15); `corvid-driver --lib`; `corvid-runtime --lib`; `cargo check --workspace`.

## Not tested

- A status read while the run is still running is not compared. The programs finish too fast to
  catch one deterministically, and slice 2's progress stream is where a running run is followed.
- A run whose answer is over 8 MB on a built server: the rule is the runtime's and its words are
  held by a unit test, but no built run that large was made.
- An assistant reading a run through its grant: the check runs the shared grant check, but no test
  starts a run with a grant.
- Whether a refusal of a receipt is recorded in the call's run: `corvid serve` names the run but
  records no `request.refused` for it, and the built server's 4xx recording arrives with #1328.

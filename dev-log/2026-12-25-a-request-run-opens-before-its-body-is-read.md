# A request's run opens before its body is read

Market-readiness item 369, found with serve's half of item 280 (#1266). Decision recorded in
`docs/proposals/a-webhook-check-is-traced-alike.md`, "A request's run opens before its body is
read".

## What was wrong

`corvid serve` opened a request's run only once the handler's path, query and body had all
decoded. A built server's route runner announces its run (`route.request`) and checks a verified
delivery (`webhook.verified`) before its compiled code reads the request
(`corvid_route_select`, then `corvid_route_path`, `corvid_route_query`, `corvid_route_body`; read,
not changed). So a refused path, query, form or body was a run on a built server and nothing on
serve, and a signed delivery whose body did not decode had its check recorded on one server
only.

## What changed

- `run_route` opens the request's run (`open_request_run`) as soon as the request passes the
  signature check and the `requires` policy, records a verified delivery's check on it, and then
  reads the path, query and body and runs the handler in it (`answer_in_run`). Every answer from
  there on, a refusal included, carries `Corvid-Run` and is exported as a finished run, as a
  built server names its run whatever it answers.
- The handler's runtime is built on the opened run (`runtime_in_run`), adding the approval
  approver and held record when the route needs them. Swapping the order is safe:
  `with_tracer_naming_source`, `with_approver` and `with_held_record` each copy every other
  field. `request_runtime`, which actions still use, is now the two steps one after the other.
- What either server answers is unchanged.

## Decisions

- **Every route, not only verified ones.** One rule, the one a built server already keeps. A
  refused request now leaves a trace on serve. That is honest (the request reached the program,
  and the `Corvid-Run` id a refused form gets back can be looked up), bounded by `keep:` like any
  run, and no new way to fill a disk: a valid request on an open route already made one run each.
- **No refusal event yet.** Neither server records why a refused run ended; the run is
  recognisable by having no `RunStarted`. A `request.refused` event (status and public error
  code, never the values sent) written by one `corvid_runtime` function needs the built
  server's runner to call it in the same change, or the two servers' traces split again. Filed
  for the readiness list; the built half is Mac's.
- **Actions are a slice of their own.** Serve decodes an action's input in `answer_action`
  before `run_with` opens the run, and a built server decodes it inside its run
  (`corvid_action_input`). Serve's action path also opens runs for durable jobs and assistant
  proposals, so it is filed, not folded in.
- Calc rules on a refused value still run on the process runtime (`holding_rules`), as before.
  They are pure, so nothing they do reaches a trace either way.

## Tested

Run in WSL on Linux, both servers (`corvid serve` and a built server) in each two-server test.

- Seen failing on the old `run_route`, then passing:
  - `a_refused_request_is_a_run_on_both_servers` (new): a refused body, a body that is not JSON,
    a refused path and a refused query, and one request that runs. Before: serve's answer to a
    refused body named no run. After: both servers answer alike, every answer names its run, and
    both hold the same five runs, the four refused ones being `route.request` and no handler.
  - `a_verified_webhook_answers_alike_on_both_servers`, with a new signed delivery whose body has
    no `id`: both answer `400 invalid_body`. Before: serve recorded three verified checks and
    the built server four. After: both record the refused one as a run holding `route.request`
    then `webhook.verified`, and no handler.
- Passing with the change: `a_refused_webhook_delivery_is_recorded_in_a_bounded_day_record`,
  `serve_webhooks`, `serve_request_traces`, `serve_refusals_in_words`,
  `a_refused_entry_names_its_field_alike_on_both_servers`,
  `a_refused_form_keeps_its_button_on_both_servers`, `a_route_and_an_approval_refuse_alike`,
  `serve_held_requests`, `serve_approval_arguments`, `two_servers_run_an_approved_request_once`,
  and `cargo check --workspace`.
- Not run: the rest of the `corvid-cli` suite (one accidental full run was spoiled by the disk
  cleaner removing test binaries mid-run and by the worktree leaving out most of `examples/` for
  lack of disk space; CI runs it), macOS and Windows, and the corpus gate.

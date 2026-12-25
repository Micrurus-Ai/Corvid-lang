# A refused action input is a run on both servers

Market-readiness item 401, found with #1302. Decision recorded in
`docs/proposals/a-webhook-check-is-traced-alike.md`, "Actions".

## What was wrong

A built server's runner opens an action call's run (`route.request`) once the caller is let in,
and its compiled code then reads the input inside that run (`corvid_action_input`). `corvid serve`
decoded the input in `answer_action` before `run_with` opened the run. So an action call whose
input was refused (a value its types refuse, a body that is not JSON) was a run on a built server
and nothing on serve, and serve's answer named no run in `Corvid-Run`.

## What changed

- `answer_action` opens the call's run with #1302's `open_request_run` as soon as the grant or the
  `requires` policy lets the caller in, on both the person's path and an assistant's grant path,
  and decodes the input after it. A refused input, a plain call to a durable action, and a keyed
  call refused or answered from what was kept are answered in that run and name it.
- The run is handed on to where the action runs: `execute_in_run`, `run_admitted` (a run receipt's
  transient run goes on in the same run) and `run_with`, which builds the handler's runtime on it
  with `runtime_in_run`, as a route does. `request_runtime` is gone: every action run is now
  opened by `open_request_run` and finished by `with_run_header`, the one way a route's is.
- Calls that have no request of their own to open a run before (an assistant's call through
  `/mcp`, its confirmed call, each run of a durable job) open it at the same place as before.
- What either server answers is unchanged.

## Decisions

- **Opened after the caller is let in, not before.** The same point a built server announces its
  run (after `admit_grant` or the policy check) and the point #1302 chose for routes. A refused
  sign-in is not a run on either server.
- **A durable job's receipt request is a run of its own.** The receipt request read the input, so
  it is a run, named on its `202`; each run of the job stays a run of its own, as before. A run
  receipt is serve-only (a built server refuses `Prefer: respond-async` by name), so there is no
  second server to match. A transient run receipt's run is the call's one run, and ends when the
  action does.
- **No refusal event yet**, as in #1302: a refused call's run is the one with `route.request` and
  no `RunStarted`.

## Found on the way

- **Fixed:** `run_with` emitted the call's `action` host event on the process runtime, outside the
  call's run; a built server emits it in the run, after `route.request`. The new test's good call
  showed it (serve's run held `route.request` only, the built server's `route.request` then
  `action`). It is now emitted on the call's run, in its own commit.
- **Filed (for the readiness list):** an assistant's confirmed call records its confirmation event
  on serve's process runtime (`assistant_endpoint`), where a built server records it inside the
  call's run (`corvid_action_begin`). No two-server trace test covers it yet.

## Tested

Run in WSL on Linux, both servers in each two-server test.

- Seen failing on the old `answer_action`, then passing: `a_refused_action_input_is_a_run_on_both_servers`
  (new, in `a_refused_request_is_a_run_on_both_servers.rs`): an input its types refuse, a body that
  is not JSON, and a good call. Before: serve answered the refused input without naming a run.
  After: both servers answer alike, every answer names its run, and both hold the same three runs,
  the two refused ones being `route.request` and no handler. With only the run moved, the same
  test then failed on the good call: serve's run held `route.request`, the built server's
  `route.request` then `action`. It passes with the `action` event moved into the run.
- Passing with the change: `a_refused_request_is_a_run_on_both_servers` (both tests),
  `serve_actions`, `serve_request_traces`, `serve_action_runs`, `serve_retried_calls`,
  `serve_refusals_in_words`, `serve_durable_runs`, `a_retried_call_is_answered_once_on_both_servers`,
  `a_ruled_parameter_is_refused_alike_on_both_servers`,
  `a_refused_entry_names_its_field_alike_on_both_servers`,
  `a_refused_form_keeps_its_button_on_both_servers`,
  `a_refused_number_is_reported_as_sent_on_both_servers`,
  `a_refusal_says_one_sentence_on_both_servers`, `a_float_too_small_to_hold_is_refused_on_both_servers`,
  `a_number_too_large_to_hold_is_refused_under_its_field_on_both_servers`,
  `a_person_makes_and_revokes_a_grant_alike_on_both_servers`,
  `an_actions_stream_is_sent_alike_on_both_servers`, `a_streamed_action_is_recorded_when_it_ends`,
  `an_assistant_reaches_the_same_tools_on_both_servers`,
  `an_assistants_cost_and_reason_are_recorded_alike_on_both_servers`,
  `an_assistants_action_shows_its_cost_and_reason`, `a_route_and_an_approval_refuse_alike`,
  `a_job_that_asks_a_person_is_refused_by_name`, `a_reversible_action_with_an_embedding_row_runs`,
  `jobs_actions`, `a_served_run_replays`, and `cargo check --workspace`.
- One run of the batch failed the new test once ("answered without naming its run") and the test
  passed on its own straight after, with no change. The build folder is shared with other
  sessions, so another session's build most likely replaced the `corvid` binary partway through
  that run. I am not certain of that cause.
- Not run: the rest of the `corvid-cli` suite (CI runs it), macOS and Windows, and the corpus gate.

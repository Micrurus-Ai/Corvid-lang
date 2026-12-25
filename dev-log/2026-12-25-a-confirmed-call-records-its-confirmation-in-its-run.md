# A confirmed call records its confirmation in its run

Market-readiness item 405, found with #1305.

## What was wrong

When a person confirms a call their assistant asked for, a built server records the
`assistant.confirmation` event (status `confirmed`) inside the confirmed call's run, after
`route.request` and before the call's `action` event (`corvid_action_begin` in `ffi_bridge`).
`corvid serve` recorded it on the server's own runtime (`assistant_endpoint::decide`), outside every
run, so the confirmed call's run did not say it had been confirmed.

The new two-server test found a second difference of the same kind. When the assistant's call is
held for the person, a built server records the held call as a run: `route.request`, then the
`assistant.confirmation` event with status `proposed`. `corvid serve` opened no run for the held
call and recorded the proposal on its own runtime.

## Which side was right

The built server. A confirmation belongs to the call it decides, so a reader of that call's run
(`corvid trace`, the run views, a collector) should see who confirmed it in the same run. Nothing
reads the event's placement: the trace schema reads it as an ordinary host event, and the
person's history (`/__activity`) comes from the activity store, not the trace. No test read
serve's old placement.

## What changed

- `actions::execute_confirmed` opens the confirmed call's run, records the confirmation in it,
  then runs the call in that run (`execute_in_run`). `decide` calls it. The event itself is still
  built by the one shared `assistant_confirmations::trace` both servers use.
- `propose` opens the held call's run (`open_request_run`, under the action's label) and records
  what the shared holding traced in it. Serve's held answer names that run in `Corvid-Run`, as
  every other answer of a run does; a built server's held answer does not yet (its runner answers
  `/mcp` itself). The test lists that one gap by name, and it is filed for the readiness list.
- `action_label` is `pub(super)` so the assistant endpoint uses the same label.
- What either server answers is otherwise unchanged.

## Decisions

- **The held call is a run.** It is a call that reached the action and was let in; the only
  difference is that it waits for the person. A built server already records it so.
- **Decline, expiry and revocation stay where they were.** A declined or expired call never runs,
  so there is no call's run to record them in. Serve records those on its own runtime; a built
  server records them from the process that decided (`told` in `assistant_endpoint_exports`).
  Whether the two place them alike is not covered by a two-server test, and is filed for the
  readiness list.

## Tested

See the pull request.

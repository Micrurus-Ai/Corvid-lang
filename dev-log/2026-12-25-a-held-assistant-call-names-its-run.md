# A held assistant call names its run on a built server

Readiness item 451, filed by Desktop with #1339.

## What was wrong

An assistant's call over `POST /mcp` to an action at `confirm` is held for the person. On a built server, the call's run was recorded, but the answer to the assistant named no run in `Corvid-Run`. `corvid serve` names it.

The built server answers that call in two steps:

1. The action's own route runs the call. Its answer names the run.
2. A second runner turns that answer into the tool result, and the tool result went back without the header.

## What changed

`assistant_answer` in the generated server (`server_render.rs`) keeps the `Corvid-Run` of the action's answer and puts it on the tool result. This applies to every assistant call the server runs through the action's route, held or allowed.

## Tested

- `a_confirmed_call_records_its_confirmation_in_its_run` now compares both servers' answers whole: the special case for the held call is removed. It fails without the change and passes with it.
- `an_assistant_reaches_the_same_tools_on_both_servers` and `an_assistants_cost_and_reason_are_recorded_alike_on_both_servers` still pass.

## Not tested

The full suite, which CI runs.

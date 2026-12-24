# A built server records what a run cost and what an assistant said

The native half of [an assistant's reason is shown](../docs/proposals/an-assistants-reason-is-shown.md). `corvid serve` already did this. Now a built server's activity entries get it too: `cost_usd`, `unknown_cost_calls` and `assistant_said`, recorded by the same rules.

## What changed

- **Cost.** A built server runs each call in a runner process of its own. That process's usage ledger already holds that run's model calls and no other's: the same records the trace's `llm.usage` events carry. So the runner does not need a second ledger like `Runtime::with_run_usage`. When the run ends, `end_activity` charges the entry from those records with `RunCost::of(&ledger.totals())` and `ActivityStore::charge`. It does this whether the run answered, failed or its stream ended, and `waits_for_approval` charges the run up to its approval, as `corvid serve` charges every run that ends.
- **Reason.** The built `/mcp` reads `params._meta.reason` with `assistant_answers::assistant_said`, the one rule. It puts it on `RunAction.said`. The built server carries it on the assistant's call (`AssistantCall.said`) into the action's call head, set by the server alone. The action's runner then keeps it on an allowed call's entry (`set_assistant_said`) and in its `action` event (`assistant_said`). It holds a confirm call through `hold_saying`, which keeps it on the entry and in the `proposed` trace. A confirmed call continues the entry the reason is already on.
- **Tests.** The cost strips #1260 added to `native_routes`, `built_server_undo` and `an_actions_stream_is_sent_alike_on_both_servers` are gone, so those tests compare the cost. `an_assistant_reaches_the_same_tools_on_both_servers` now sends a reason on an allowed call and on the confirm calls, and compares cost and reason on both servers.

## The test that runs both

`an_assistants_cost_and_reason_are_recorded_alike_on_both_servers` sends the same calls through `/mcp` to `corvid serve` and to the built server, for a program whose prompt costs $0.0042 a call, and compares the person's entries. It covers:

- an allowed call with a reason;
- a reason with a direction override and a tab, cleaned to spaces;
- an allowed call with no reason;
- the person's own call, at $0;
- a held call with a reason past the 500-character cap and markup in it, confirmed and run, keeping its reason and its own `reason` input apart.

## Fixed on the way

A native arithmetic failure (`corvid_runtime_fail`) ended the process directly. So did the other runtime errors raised on the Rust side: `native_scalar::runtime_trap`, a `Decimal` outside its bounds, a rule that ran out of steps, and a refused rule value. All of them skipped `answer_stop`, the path every other stop takes. The run never ended its own entry, so the server's second process ended it with no cost, and a served stream that stopped this way got the server's failure event, not the runner's. All five now end through `outage::stop_program`. `native_routes::a_built_server_runs_an_action_and_records_it_as_corvid_serve_does` (`10 / 0`) failed on the missing cost before this fix and passes after.

## Found and filed

A run the built server stops from outside, either past its time or as a stream whose caller left, is ended by a second process. That process made none of the run's model calls, so the entry shows no cost. It is filed on the backend and AI roadmap; the stronger version has the runner report what it has spent as it goes. The C runtime's own stops (an index out of bounds, a text refinement, a failed allocation) still call `exit(1)`; filed. A first run of `an_actions_stream_is_sent_alike_on_both_servers` showed a failed stream's entry with no cost, and I took it for `corvid serve`'s. It was the built server's (the assertion puts the built server's record first), and it came from the direct exits fixed above. `corvid serve` charges every ending once (Desktop checked this, and #1265 guards it). The test compares every entry's cost. The interpreter's own gap (a run released by an approval is not charged) was filed by #1260 and is unchanged here.

## Tested

See the pull request: the new test, the four comparison tests, Desktop's `an_assistants_action_shows_its_cost_and_reason`, `cargo check --workspace --all-targets`.

## Not tested

PostgreSQL activity stores (these tests use SQLite). The Playwright check of the activity panel (`scripts/verify_project_board.py`) runs against `corvid serve` only.

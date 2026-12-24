# An assistant's action shows its cost and its reason: corvid serve's half

Proposal: `docs/proposals/an-assistants-reason-is-shown.md`. The many-languages demo
(`docs/proposals/one-app-for-every-language-and-agent.md`, step 3) promises that a person
sees what an assistant's action cost and why it was asked. The activity list showed neither.

## What changed

- A run gets its own usage ledger (`Runtime::with_run_usage`), which receives the same
  `LlmUsageRecord` the server-wide ledger and the trace's `llm.usage` event get. Once the run
  ends, `LlmUsageLedger::totals` (the totalling rule `totals_by_provider` already used, now
  shared through `LlmUsageTotals::add`) is charged to the entry with `ActivityStore::charge`,
  which adds to what earlier runs of the same call spent. A stream's run is charged when the
  stream ends.
- The entry carries `cost_usd` (exact, by the published-spend rule) and, when any,
  `unknown_cost_calls`. Absent until a run ends.
- An assistant's reason travels in `params._meta.reason`.
  `assistant_answers::assistant_said` reads it, turns control and direction characters into
  spaces, and caps it at 500 characters with `…`. `assistant_confirmations::hold_saying` keeps
  it on a held call's entry and its `proposed` trace event; an allowed call carries it in the
  `action` event's surface, and `activity_log::begin` keeps it on the entry.
- The activity panel shows "Cost: $0.0042" / "No cost" / unknown calls, and "The assistant
  said: “...”" as text in the entry's list.
- New store columns `cost` and `assistant_said`, added in place to an existing store.

## Decisions

- `_meta.reason` over an `arguments` field (collides with an action's own input named
  `reason`, as the test's `note` action has) or a header (per connection, not per call).
- 500 characters: a few sentences of why; more lets an assistant crowd the person's page.
- Cost on every entry, not only an assistant's: it is a fact about the run.
- The reason is in the trace, as data under `assistant_said`, so replay and audit see what
  the person saw. Nothing reads it for a decision.

## Both servers

A built server serves `/mcp` and `/__activity` and reads the same store, so it shows what is
recorded, but records neither cost nor reason. Runs on the interpreter; native is open. The
tests comparing the two servers' entries (`native_routes.rs`, `built_server_undo.rs`,
`an_actions_stream_is_sent_alike_on_both_servers.rs`) leave `cost_usd` and
`unknown_cost_calls` out, with a note. Filed on the backend and AI roadmap.

## Found and strengthened

- `docs/reference/cli.md` said pending confirmations are held in memory and lost on restart;
  they are kept in the activity store since AA-1b. Fixed.
- Filed: a run a reviewer's approval releases is not charged to its entry
  (`approval_activity::ran_after_approval`).

## Tested

- `an_assistants_action_shows_its_cost_and_reason` (2), seen failing first with the serve
  wiring switched off (no `cost_usd`, no `assistant_said`), then passing: an allowed call with a
  model call and a reason shows `cost_usd` 0.0042 and the words, in the list and by ID; a call
  without a reason shows none; a person's run with no model shows 0; a held call keeps a long
  reason cut to 500 characters with its markup as text, apart from the action's own `reason`
  input, and keeps it after it runs; the panel script labels, quotes and sets it as text.
- Unit: the store's charge and reason (added up across runs, exact), the reason's cleaning and
  cap; corvid-runtime library tests matching activity, assistant, usage and confirm (32).
- `serve_activity`, `serve_actions`, `serve_activity_undo`, `serve_activity_undo_rows`,
  `serve_action_runs`, `serve_durable_runs`, `the_board_tells_an_assistant_what_is_selected`,
  `reading_club`, `pages_look_good_by_default`, `a_served_action_reaches_its_mcp_servers`.
- `cargo check --workspace --all-targets`; `scripts/launch_check.py --on-a-pull-request`.

## Not tested

- The tests that build a native server (`native_routes`, `built_server_undo`,
  `an_actions_stream_is_sent_alike_on_both_servers`,
  `an_assistant_reaches_the_same_tools_on_both_servers`) were not run locally; CI runs them.
  Their only change is leaving the cost out of what they compare.
- The panel in a browser: `scripts/verify_project_board.py` now checks the labelled, quoted
  reason with its markup shown as text, and "No cost", but it was not run locally (Playwright);
  CI runs it.
- A durable job's second run adding to the first is held by the store's unit test, not by a
  served job.

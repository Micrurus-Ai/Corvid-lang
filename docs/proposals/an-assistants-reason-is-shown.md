# An assistant's action shows its cost and its reason

When an assistant calls an app's action through `POST /mcp`, the person's activity list says which assistant asked, with which inputs, and what happened. It did not say what the run cost or why the assistant asked. The many-languages demo ([one app for every language and agent](one-app-for-every-language-and-agent.md), step 3) promises both. This page decides where each comes from and how it is shown.

## In a program

Nothing changes in the source. An action an assistant may call is written as before:

```corvid
prompt summarize(card: Int) -> String:
    "Summarize card {card}."

action summarize_card(card: Int) -> String requires permission("board.edit"):
    assistants: allow "Summarize a card."
    return summarize(card)

action note(card: Int, reason: String) -> String requires permission("board.edit"):
    assistants: confirm "Note why a card moved."
    return "noted " + card.to_string() + ": " + reason
```

The assistant says why in the call's `_meta`:

```json
{"jsonrpc": "2.0", "id": 1, "method": "tools/call",
 "params": {"name": "summarize_card", "arguments": {"card": 3},
            "_meta": {"reason": "The person asked for a summary of card 3 before the meeting."}}}
```

The person's record (`GET /__activity`) then has:

```json
{"action": "summarize_card", "requested_by": {"kind": "assistant"},
 "assistant_said": "The person asked for a summary of card 3 before the meeting.",
 "execution": {"status": "succeeded", ...}, "cost_usd": 0.0042, ...}
```

The activity panel shows "The assistant said: “The person asked for a summary of card 3 before the meeting.”" and "Cost: $0.0042". A run that called no model shows "Cost: No cost".

## Cost

**Where it comes from.** A model call's cost is worked out once, where the call is made (`Runtime`'s model dispatch), into an `LlmUsageRecord`. That record already goes to the server's usage ledger and, as `llm.usage`, to the run's trace. A run now also gets a ledger of its own (`Runtime::with_run_usage`), which receives the same records. When the run ends, its ledger is added up by the one totalling rule (`LlmUsageLedger::totals`, the rule `totals_by_provider` uses), and the result is charged to the run's activity entry. There is no second costing.

**What the entry holds.** `cost_usd`: the known spend in dollars, exact, written as a JSON number where a number reads back exactly and as decimal text otherwise (the rule every published spend follows). `unknown_cost_calls`: present only when some model call's cost is not known (an unpriced model on a billed provider). Such a call is never counted as $0. Absent before any run has ended, so a call still waiting for the person shows no cost.

**Every run is charged, and runs add up.** A failed run's model calls were paid for too. A call a durable job runs more than once is charged for each run. A run that answers a stream is charged when its stream ends, since its model calls are made as it is sent. A call replayed from a durable job's journal is not charged again, as the usage ledger already does.

**Every entry, not only an assistant's.** What a run cost is a fact about the run, so a person's own calls show it too.

**Not yet charged:** a run a reviewer's approval releases (the approval path records its run separately, `approval_activity::ran_after_approval`). Filed as a widening below.

## Reason

**Where it travels: `params._meta.reason`.** MCP's `tools/call` has no field for why. The alternatives:

- **A `reason` field in `arguments`.** Rejected: `arguments` is the action's input, checked against its types. An action may have its own input named `reason` (the `note` action above does), and the two would collide. The assistant's words would be mixed into what the action runs on.
- **A header.** Rejected: an MCP client sets one header set for its whole connection, not one per call, and a reason belongs to a call.
- **`_meta.reason`.** Chosen. `_meta` is MCP's own place, on every request, for what is not the tool's input; clients already send `_meta.progressToken` there. An unprefixed key is the client's to use. It cannot collide with an action's input, and a client that does not send it changes nothing.

**What is kept.** At most 500 characters (`assistant_answers::MOST_SAID`). That is several sentences of why, which is what a person reading their activity needs. More would let an assistant push what was actually done off the person's screen and fill their history with text nobody asked for. A longer reason is cut and ends in `…`, so the person can see it was cut. Every control character and every character that changes text direction becomes a space, so the words cannot hide or reorder what is shown around them. A reason that is blank or not text is not kept. A reason that is not kept does not stop the call: it is an optional note, never part of what the action runs on.

**How it is shown.** In the panel, labelled "The assistant said", in quotation marks, set as text (never as markup), so it reads as the assistant's words and not as something the app found. It is a term and its description in the entry's list, so a screen reader reads the label with the words. An entry with no reason says nothing about one.

**What it is never used for.** No check reads it: not a permission, not a confirmation, not an approval, not a grant. Nothing an AI says is authority. It is not copied into any log as fact.

**Is it in the trace?** Yes, as data under the key `assistant_said`: on the `action` event of a call that runs at once (`assistants: allow`), and on the confirmation's `proposed` event of a call held for the person. Replay and audit then see what the person saw. Keeping it out would leave the trace with less than the person's own history.

## The three tiers

- **Backend:** the run already knows what each model call cost; this keeps that per run and records it on the call it belongs to.
- **Interface:** the activity panel shows cost and reason without the developer writing anything. The panel is shared by both servers.
- **AI:** the assistant can say why, through the protocol's own field, and the person sees it labelled as the assistant's words. An assistant reading the person's record (with their authority) reads the same typed `cost_usd` and `assistant_said`.

## Both servers

A built server serves `/mcp` and the activity list, so the feature has a native half. This change builds `corvid serve`'s half, and the parts both halves share:

- `assistant_answers::assistant_said` (reading and capping the reason),
- `assistant_confirmations::hold_saying` (holding a call with its reason),
- `ActivityStore::charge` and `set_assistant_said`, and the entry's `cost_usd`, `unknown_cost_calls` and `assistant_said`,
- `Runtime::with_run_usage` and `LlmUsageLedger::totals`,
- the activity panel's text.

A built server reads the same store, so it shows whatever is recorded. Since 2026-12-24 it records both too. A built server runs each call in a runner process of its own, so that process's usage ledger holds that run's model calls and no other's. The runner charges the entry from those records by the same rule (`RunCost::of` over `LlmUsageLedger::totals`) when the run ends: when it answers, fails, waits for an approval or its stream ends. Its `/mcp` reads the reason with `assistant_said` and hands it to the action's runner through the server, which keeps it on an allowed call's entry and holds a confirm call through `hold_saying`. The tests that compare the two servers' entries now compare `cost_usd` and `unknown_cost_calls`. Not yet: a run the server stops from outside (past its time, or a stream whose caller left) is ended by a second process, which made none of the run's model calls, so its entry shows no cost. That is filed on the backend and AI roadmap.

## Slices

- [x] `corvid serve`: cost on every ended run's entry, reason on an assistant's entry, both in the panel and the trace.
- [x] A built server records the same (its runner and `/mcp`), with one test that runs both servers. Built 2026-12-24.
- [ ] A run a reviewer's approval releases is charged to its entry.

## Out of scope

- Showing cost in currencies other than dollars: model prices are declared in dollars.
- Tokens on the entry: the person needs what was spent, not how it was counted. The trace has the tokens.

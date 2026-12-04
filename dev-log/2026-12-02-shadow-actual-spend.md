### The shadow daemon checks budgets against what was spent (XM-3c)

The shadow daemon replays recorded runs and raises an alert when a replay passes its agent's `@budget`. It worked out the replay's cost by adding the routing estimates in the trace's `ModelSelected` events, which say what a model was expected to cost when it was chosen, not what the call actually cost. It compared them as floats.

**Now:** a replay's cost is its actual spend. That is every `llm.usage` event's `cost_usd`, read in either form (a number or decimal text) by the one spend reader and added exactly. The budget is the IR's exact amount, and alerts and the OpenTelemetry export write amounts through `json_number`. The burn-rate forecast is an estimate, so it converts to a number at its edge.

**Decisions:** a `parallel` arm plan's reported cost stays a number derived from the exact profile, because the arm event reports progress and isn't a charge.

This completes exact money from source to every reader ([proposal](../docs/proposals/exact-money-in-the-ir.md)).

**Proof:** `a_replays_cost_is_its_usage_events_spend_exactly`. A replay spending 0.1 and 0.2000000000000000001 costs exactly 0.3000000000000000001, which is over a $0.3 budget. Another event that happens to carry a `cost_usd` isn't counted. The shadow daemon's tests pass.

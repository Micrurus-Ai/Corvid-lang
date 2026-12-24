# An assistant's action shows its cost and its reason

Under `corvid serve`, the person's activity now says what each run cost, and, when an assistant asked, why.

**Cost.** Once a run ends, its entry in `GET /__activity` has `cost_usd`: what the run spent on models, exactly, from the same usage records that go to the trace. A run that called no model has `0`, and the activity panel says "No cost". A model call whose cost nobody knows (an unpriced model on a billed provider) is counted in `unknown_cost_calls`, never as $0. A call that runs more than once, such as a durable job's retries, adds every run's cost.

**Reason.** An assistant says why in its MCP call:

```json
{"method": "tools/call",
 "params": {"name": "summarize_card", "arguments": {"card": 3},
            "_meta": {"reason": "The person asked for a summary of card 3."}}}
```

The reason goes in `_meta`, not in `arguments`, so an action's own input named `reason` stays the action's. The entry keeps it as `assistant_said`, at most 500 characters (a longer one ends in `…`). The panel shows it as "The assistant said", in quotes, as text. Nothing checks or decides by it: it is what the assistant said, not a fact. It is in the trace too, under `assistant_said`.

A call without a reason shows nothing about one.

A built server shows whatever the activity store holds, but does not record cost or reason yet.

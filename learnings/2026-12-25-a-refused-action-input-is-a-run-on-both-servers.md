# A refused action input is a run on `corvid serve` too

When a program declares `traces:`, `corvid serve` now records an action call (`POST /actions/<name>`) as a run as soon as its caller is let in (by the action's `requires` policy, or an assistant's grant), before it reads the call's input.

So a call whose input is refused, because a value breaks the action's types or rules or the body is not JSON, is a run of its own. Its trace holds `route.request` and nothing else, because the action never started. The answer is unchanged, and it names the run in the `Corvid-Run` header, as every other answer does.

A call that runs now records its `action` event in its own run, after `route.request`, where a server built with `corvid build --target server` records it. Before, `corvid serve` recorded that event outside the call's run.

This is what a built server already recorded.

Also:

- A plain call to a durable action, refused with `409 respond_async_required`, and a call with an `Idempotency-Key` that is refused or answered again from what was kept, are runs too and name their run.
- A call made with `Prefer: respond-async` names no run on its `202` receipt, as before; the run is the action's one run and ends when the action does. A durable action's receipt names the receipt request's run; each run of the durable job is a run of its own.
- A call refused by its `requires` policy is still not a run.

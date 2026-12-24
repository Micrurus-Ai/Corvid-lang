# An assistant's action shows its cost and its reason

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

Under `corvid serve`, the person's record of a call (`GET /__activity` and `GET /__activity/<id>`) has two new fields:

| field | when | what |
| --- | --- | --- |
| `cost_usd` | once a run of the call has ended | what its runs spent on models, in dollars, exactly: a JSON number where one reads back exactly, decimal text otherwise. `0` for a run that called no model. |
| `unknown_cost_calls` | only when some model call's cost is not known | how many such calls; they are not in `cost_usd` and never count as $0 |
| `assistant_said` | only when the assistant that asked sent a reason | its words from the MCP call's `params._meta.reason`, at most 500 characters |

The activity panel shows them as "Cost: $0.0042" (or "No cost") and "The assistant said: “...”".

The trace's `action` event of an assistant's call that runs at once, and the `proposed` confirmation event of one held for the person, carry `assistant_said` when one was sent.

A built server does not record either yet. Its entries have neither field.

## Why

A person reading what was done in their name could see which assistant asked and what happened, but not what it cost or why it was asked.

## Who is affected

A program or assistant that reads `/__activity` and compares an entry's fields exactly. Entries now carry `cost_usd` once a run ended, and may carry `assistant_said` and `unknown_cost_calls`. Records written by an earlier release read back unchanged, without these fields.

## What to do

Nothing. To show why an assistant acts, have it send `"_meta": {"reason": "..."}` in `tools/call`'s `params`.

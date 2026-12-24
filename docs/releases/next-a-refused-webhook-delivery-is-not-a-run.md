# A refused webhook delivery is recorded in a day's bounded record, not as a run

This page is the record the next release's notes copy under "what to change". It is not a release's notes by itself.

## What to change

On a server built with `corvid build --target server`, a refused delivery to a `verified` route no longer writes a run trace of its own. It is one `webhook.refused` line in that day's `refused-deliveries-YYYY-MM-DD.jsonl` in the traces directory, with the same fields as before: route, scheme, delivery id and error. A day's file records at most 1,000 refusals, then one `webhook.refused_more` line counts the rest.

If a tool of yours looks for refused deliveries among the run traces, read the day's record instead.

`corvid serve` now records deliveries too, the same way: a verified delivery's check as `webhook.verified` right after its run's `route.request`, and a refused one in the same day's record. Before, serve recorded no delivery at all.

A verified delivery's run no longer records a `std.secrets.read` event for the route's signing secret. The secret is the server's configuration, which `corvid serve` reads once at startup, outside any run.

## What did not change

Every answer is the same: a refused delivery is still 401 with the same body. `webhook.verified` keeps its name and fields, and comes right after the run's `route.request`. `corvid serve` answers every delivery as before.

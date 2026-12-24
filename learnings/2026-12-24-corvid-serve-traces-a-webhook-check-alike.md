# `corvid serve` records a webhook delivery as a built server does

With a `traces:` block, `corvid serve` now records each delivery to a `verified` route:

- A delivery whose signature checks out is recorded as `webhook.verified` in the run that handles it, right after the run's `route.request`.
- A refused delivery (bad signature, changed body, signed too long ago, unsigned) is not a run. It becomes one `webhook.refused` line in that day's `refused-deliveries-YYYY-MM-DD.jsonl` in the traces directory, holding the route, the scheme, the provider's delivery id and the error. It never holds the payload or the signature. A day's file records at most 1,000 refusals, then one line counts the rest.

Before this, serve recorded no delivery at all: its check wrote to a runtime whose events reached no trace file.

A server built with `corvid build --target server` records the same way, and one test runs the same deliveries on both and compares what each recorded. What either server answers the sender has not changed.

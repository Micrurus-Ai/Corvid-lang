# A refused webhook delivery is recorded in a bounded day record

On a server built with `corvid build --target server`, a program with a `traces:` block now records a verified route's deliveries like this:

- A delivery whose signature checks out is recorded as `webhook.verified` in the run that handles it, right after the request.
- A refused delivery (bad signature, changed body, signed too long ago) is not a run, so it leaves no run trace. It becomes one `webhook.refused` line in that day's `refused-deliveries-YYYY-MM-DD.jsonl` in the traces directory. The line holds the route, the scheme, the provider's delivery id and the error. It never holds the payload or the signature.

Anyone can send a forged delivery, so the day's file is bounded. It records at most 1,000 refusals, and after that one line counts the rest. `keep:` removes old days' files as it removes runs.

Before this, a built server wrote a whole run trace for each refused delivery.

`corvid serve` does not record deliveries yet. It will record them the same way.

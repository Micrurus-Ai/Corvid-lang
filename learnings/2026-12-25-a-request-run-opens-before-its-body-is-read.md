# A refused request is a run on `corvid serve` too

When a program declares `traces:`, `corvid serve` now records a request as a run as soon as it passes the route's checks (a `verified` route's signature check and the route's `requires` policy), before it reads the request's path, query or body.

So a request whose path, query, form or body is refused is a run of its own. Its trace holds `route.request`, and on a `verified` route `webhook.verified` after it, and nothing else, because the handler never started. The answer is unchanged, and it names the run in the `Corvid-Run` header, as every other answer does.

This is what a server built with `corvid build --target server` already recorded. Before this, `corvid serve` wrote no trace for a refused request, so a signed webhook delivery whose body did not decode was recorded on a built server and not on serve.

Unchanged:

- A webhook delivery whose signature fails is not a run. It is one line in the day's record of refused deliveries.
- A request refused by its route's `requires` policy is not a run on `corvid serve`.
- An action call (`POST /actions/<name>`) whose input is refused is a run too, since the next change (see "A refused action input is a run on `corvid serve` too").
- Neither server yet records an event saying why a refused run ended. A refused run is the one with no `RunStarted` event.

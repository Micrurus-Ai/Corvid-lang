# A declined call records why in its run

When a program declares `traces:`, a call an assistant asked for that ends without running is now recorded under `corvid serve` in a run of the request that ended it:

- The person declines it (`POST /__confirmations/<id>/decline`): a run holding `route.request` for `POST /__confirmations/{id}/decline`, then `assistant.confirmation` with status `declined`.
- The person confirms it after its 15 minutes: a run for `POST /__confirmations/{id}/confirm`, holding `assistant.confirmation` with status `expired`. A call under a grant that has ended is recorded the same way, with status `revoked`.
- The person revokes the grant it was asked under (`DELETE /__delegations/<id>`): a run for `DELETE /__delegations/{id}`, holding the grant's `delegation` event (`revoked`), then `assistant.confirmation` with status `revoked` for each call that was still waiting.
- Making a grant (`POST /__delegations`) is a run too, holding its `delegation` event (`created`).

Each event names the held call in `confirmation`, so it can be joined to the held call's own run. The answer names the new run in the `Corvid-Run` header.

Before, `corvid serve` recorded these events outside every run. A server built with `corvid build --target server` records them in a run of the deciding request too, but that run does not yet hold the request's `route.request`, and its answer does not name the run.

What either server answers is otherwise unchanged. The person's history (`/__activity`) is unchanged.

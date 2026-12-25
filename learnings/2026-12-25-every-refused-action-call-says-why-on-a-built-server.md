# Every refused action call says why on a built server

A server built with `corvid build --target=server` now records every refused action call in its run, as `corvid serve` does. That covers a call sent as a media type no action reads (415), and a keyed call refused for its `Idempotency-Key` (400, 422 or 409). Each run ends with a `request.refused` event naming the status and the error code, and nothing the call sent.

A keyed call to an action that answers a stream is still refused with 400, and its answer now names its run in `Corvid-Run` on a built server too.

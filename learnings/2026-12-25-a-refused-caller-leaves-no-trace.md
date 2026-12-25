# A refused caller leaves no trace on a built server

A request whose caller a route's `requires` refuses is not a run. A server built with `corvid build --target=server` now leaves no trace for it in the traces directory, as `corvid serve` leaves none, and sends nothing to a declared collector.

Before, the built server left a trace file holding no request.

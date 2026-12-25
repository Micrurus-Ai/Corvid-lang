# The same request sent at the same moment runs once on a built server

A server built with `corvid build --target=server` now does what `corvid serve` does when the same request arrives twice at once at an entry point behind `@approval`. The first runs up to its `approve`. The second waits, then joins that approval. Both are answered `202` with the same approval, and the work before the `approve` is done once.

Before this, on a built server, both requests ran that work, so a double click wrote a ledger row twice.

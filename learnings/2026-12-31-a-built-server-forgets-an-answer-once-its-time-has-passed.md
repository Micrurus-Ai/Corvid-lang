# A built server forgets an answer once its time has passed

A built server that declares `retries answered for: 24 hours` now forgets each kept answer once that time has passed: the next call with an `Idempotency-Key` removes every answer older than the declared time. Before, the answers stayed in the server's data directory for good.

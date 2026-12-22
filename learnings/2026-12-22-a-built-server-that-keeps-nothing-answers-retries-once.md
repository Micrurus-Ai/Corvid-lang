# A built server that keeps nothing answers a retried call once

A built server started with `CORVID_SERVE_STATE=memory` used to answer every call that carried an `Idempotency-Key` with `500 store_failed`. It now answers a retried call once, as `corvid serve` does: the first call runs, and a retry with the same key gets the kept answer, marked `Idempotent-Replayed: true`. The answers last as long as the server runs. They are kept in the directory the server makes for its run, which it removes when it stops.

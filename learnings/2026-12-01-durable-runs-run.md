# 2026-12-01: a durable action run survives a restart

Calling a durable action with `Prefer: respond-async` returns the usual run receipt. The run is then kept on disk, so `GET /runs/<run>` reads the same run after `corvid serve` restarts.

- **States:** `queued`, `running`, `waiting` (with the provider's reason, its counts when it reports them, and the next check time), then `succeeded` or `failed` with the result and `expires_at_ms`.
- **Access:** the run runs as the person who started it, and their access is checked again before each run. If they lose it, the run stops with `access_revoked`.
- **Who can read it:** only that person can read the run.

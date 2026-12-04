# 2026-12-01: follow a durable run live, across a restart

`GET /runs/<run>/progress` streams a durable run's state as it changes: `queued`, `running`, and `waiting` with the provider's counts, until it ends `succeeded` or `failed` and the stream closes. Event IDs keep increasing across a server restart, so a page that reconnects picks up where it was. Read the result from `GET /runs/<run>`.

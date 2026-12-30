# A built server keeps the declared time limit

A built server ends a request at the limit its program declares (`timeout: 30s` on the server, or a route's or action's own), as `corvid serve` does. The caller gets `504` with `{"error": "request_timeout", "detail": "this request did not finish within its 30-second limit"}`. The run's trace and the person's activity record both end failed with that sentence. A streamed answer is held to the limit for each wait between items. A run given a receipt (`Prefer: respond-async`) is answered at its `202` and goes on.

A block `atomic:` still open at the limit commits nothing. A commit that has begun finishes, and the stop comes right after it: what was done stays done.

`CORVID_HANDLER_TIMEOUT_MS` is read only for a server that declares no limit. A server started with it set says so, and so does `corvid doctor`. It is no longer read after 2027-06-30.

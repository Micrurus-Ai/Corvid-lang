# A built server cancels a run

A run started with `Prefer: respond-async` can be cancelled after `corvid build --target=server`, as under `corvid serve`:

```
POST /runs/<run>/cancel
```

A run still going answers `202` with its status. It stops at its next tool or model call and ends `cancelled`, and its result is status `499` with `{"error": "cancelled", "detail": "the person who started this run cancelled it"}`. A run that had already ended answers `200` with its final status, unchanged. Only the person who started the run may cancel it, a session's request carrying its CSRF token; anyone else is told there is no such run. Nothing that already ran is undone, and the person's record at `/__activity` says they stopped the run.

Native code also now stops a model call in a `parallel:` block whose other branch failed, as the interpreter does.

# A built server follows a run's progress

A page or an assistant that starts a long action with `Prefer: respond-async` can now follow it on a built server as under `corvid serve`. `GET /runs/<run>` gives the run's fan-out counts. `GET /runs/<run>/progress` streams one snapshot per change, then the final one with how the run ended, and closes. The person who started the run is checked again before every snapshot and once a second while nothing changes, so a signed-out person stops receiving it.

Cancelling a run on a built server is not built yet, and is refused with `501 run_receipts_not_built`.

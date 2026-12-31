# A durable run shares the Python host (readiness 392)

**What changed.** A test holds what a built server already did: a durable run (an action asked with `Prefer: respond-async`) reaches the same Python host as the routes. A request, a durable run and a request count 1, 2, 3 on `corvid serve` and on a built server. No runtime change.

**Why no design.** Item 392 said `corvid serve` runs its durable jobs in its own process and a built server's job worker does not. Desktop checked: `corvid serve` runs no job queue in its own process, only durable runs. `corvid jobs run` is a separate worker with its own Python on both engines, so it gives the same answer on both. A built server's durable runs are route runners started after the host, and the host's address and token are set on the server process, so every runner inherits them. A draft proposal for a built server running its own job worker was dropped: neither engine does that, and it would be a new feature for both, not a parity fix.

**Corrected.** The warm-Python proposal and learnings entry said the job worker diverged; both now say what was checked.

**Tested.** `a_built_server_keeps_python_warm`: 3 passed, the new `a_durable_run_shares_the_routes_python_on_both_servers` included. The launch check.

**Not tested.** The new test was not shown failing against a runner without the host's address; it only shows the shared count. A run with its own Python would count 1 for the run and 2 after it.

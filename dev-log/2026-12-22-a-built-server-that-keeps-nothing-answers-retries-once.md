# A built server that keeps nothing answers a retried call once

Readiness item 284.

**What was wrong.** Told `CORVID_SERVE_STATE=memory`, a built server answered every call with an `Idempotency-Key` `500 store_failed`. The reason given was that each call runs in a process of its own, so there was nowhere to keep the answer. That reading was wrong. A built server that keeps nothing already makes a directory for its run, where its sign-ins, approvals and CSRF secret live, gives it to every runner as the data directory, and removes it when it stops. `corvid serve` keeps such answers in memory for its run.

**What.** The runner no longer refuses in that mode. It keeps the answers in `answered_calls.sqlite` in that directory, so they last as long as the server runs and are gone when it stops, as under `corvid serve`.

**Tested.**

- `a_built_server_can_be_told_to_keep_nothing` (3 tests). The sign-in test now also sends the same keyed call twice to a built server that keeps nothing and to `corvid serve`, and compares the two answers: `200`, then the kept answer marked `Idempotent-Replayed: true`. It also checks that the answer is kept in the run's own directory. Before the fix the built server answered `500 store_failed` twice.
- `corvid serve` is started with a data directory in that test, since a person can be signed in by hand only there. Its in-memory store is the same store, in memory.

**Not tested.** That the answers are gone after a restart: the directory is removed when the server stops, as the existing stop tests check.

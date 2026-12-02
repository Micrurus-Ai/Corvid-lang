### Durable runs work as many at once as the program declares (DC-1)

`corvid serve` ran a program's durable action runs one at a time. A run waiting on a provider released the worker, but a busy run, such as a chain of ordinary prompts before its batch, made every other run queue behind it. Nobody chose that limit: serve assumed it. How hard to work the providers, the database and the machine is a load and cost choice, so it is now declared, as `parallel for` declares `at most N`.

```corvid
server app:
    runs kept: 168 hours
    runs at once: 4
```

**Now:**
- **Declared, never assumed.** `runs at once: <INT>`, from 1 to 256 (`E0731`), sits beside `runs kept:`. A program with a durable action that leaves it out refuses to start, naming the line to write. Two servers declaring different counts refuse to start, as for `runs kept:`.
- **Run beside each other.** Serve's worker keeps up to N runs busy, leasing ready runs in the queue's order whenever a slot is free, so no run is passed over. Each run renews its own lease. A run waiting on a provider holds no slot.
- **No protocol change.** A run waiting for a slot reads `queued`, as frontend agreed.

**Decisions:** the [proposal](../docs/proposals/durable-run-concurrency.md) weighed keeping one at a time, a default such as 4, and a `corvid.toml` setting. Each is a hidden or misplaced load choice. Frontend agreed 2026-12-02 that the field is safe for the shared parser, and accepted `runs kept: 168 hours` in place of the `7 days` in their original answer. The durable-runs proposal now notes the correction beside that answer.

**Found and filed:** a count per action, so one heavy action cannot take every slot.

**Proof:** `crates/corvid-cli/tests/serve_durable_runs.rs`:
- with `runs at once: 2`, two runs kept busy by a slow prompt read `running` at once and the third reads `queued`, then runs when a slot frees;
- serve refuses to start without the count, or with two different counts;
- `E0731` for 0 and 257, and 256 accepted.

### One decision per approval, kept in the approval's own store

**Why.** Two `corvid serve` processes sharing a data directory could both run an approved request: each kept its own note of what it was deciding (issue #666, market readiness item 148). This is the first of three slices in [the proposal](../docs/proposals/an-approved-request-runs-once.md): the store. No endpoint uses it yet, so the fault is still open and nothing a user sees has changed.

**What this change does.**
- `approval_queue/decision_in_progress.rs`: a table with one row per approval being decided. `begin_decision` reads and writes in one transaction; `approve_begun_at` and `deny_begun_at` record for the decider that began and remove the row in the same transaction; `give_back_decision` returns a decision whose request did not run to one; `close_interrupted_decision` denies an approval whose decider is gone, and the audit record names the decider and says the request may have run.
- `approve`, `deny` and `expire`, which do not begin, are refused while a decision is in progress. Their names and arguments are unchanged.
- `approval_decider.rs`: who decides. A value the caller makes: a random name and, with a data directory, a lock on a file of that name. `is_alive(data_dir, name)` answers from any process. Dropped cleanly it removes its file.
- `process_lock.rs`: the lock on a file that says a process is alive. Held uploads used the same idea; they now call this, so there is one implementation.

**Decided with Mac.** The decider is passed in by the caller and is not one per long-lived server. A built server runs one process per request; with the decider made in that process, a runner that is killed leaves a decision that reads as interrupted, with no special case.

**Found and strengthened.** An expiry that changed nothing (the approval was decided between its check and its write) was still audited as an expiry and reported as done. It is now refused, as approve and deny already were.

**Filed.** Removing the lock files of deciders that died, and a store several machines can share, are on the backend list under this item.

**Tested.** In WSL (Linux): 29 tests of the approval queue, the decider, the lock and held uploads pass. New ones: two connections to one file begin on forty approvals at the same moment and each is begun by exactly one; a record by a decider that did not begin is refused and removes nothing; a decision that did not begin is refused while one is in progress and is not audited; an interrupted decision stays refused to approval and is closed by a denial that names its decider; a store written before gains the table when opened. `cargo check --workspace` passes.

**Not tested.** The file lock on Windows and macOS, which CI runs. Two real server processes: that is the next slice's test, and it is the one that fails today. I did not run the forty-approval test against a store without the single transaction, because the table's key refuses the second row anyway; the test holds the outcome, not which of the two guards gives it.

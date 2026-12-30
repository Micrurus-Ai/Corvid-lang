# A busy store does not refuse a write that could wait, and says so when it cannot

**What was seen.** On 2026-12-28 the test `calls_from_separate_connections_with_one_key_run_once` failed in CI (job 162189047587, on an unrelated pull request). Seven of its eight callers were answered "database is locked" by `AnsweredCalls::arrive`, although each connection waits five seconds for another writer.

**What happened, in SQLite's terms.** The runner's disk had stalled just after a three-minute build. The log shows it: the seven callers failed within nine milliseconds of each other, thirteen seconds after the test before them ended; the eighth caller finished eight seconds after that; and other tests that write a store took tens of seconds at the same moment. The eighth caller held the write lock (RESERVED, then EXCLUSIVE) while its commit waited for the disk. The seven were at `begin immediate`, asking for the same lock. The busy handler did wait for them, the whole five seconds, and then gave up, and SQLite answered `SQLITE_BUSY`. So the first guess, that the busy handler was never called, was wrong for this store: its arrival was already one immediate transaction.

That guess was right for other stores. A transaction that reads and then writes holds a read lock (SHARED) when it asks for the write (RESERVED). If another connection holds RESERVED by then, SQLite does not call the busy handler, because the writer needs every reader gone before it can commit and this reader would be waiting for the writer; it answers `SQLITE_BUSY` at once. Four stores began such transactions with rusqlite's plain `transaction()`, which is deferred.

**What a caller got before.**

| step | `corvid serve` | a built server |
| --- | --- | --- |
| the store cannot be opened | refuses to start, naming the file | the runner answers the call `500 store_failed`; the action does not run |
| admitting a keyed call fails | `500 store_failed` with SQLite's words; the action does not run | the same, from the runner |
| keeping the answer fails | prints "an answer could not be kept for retries", answers the caller; the key reads as still running for ten minutes, then a retry runs again | the same: the keeping run of the runner ends 1 and the server prints the line |

No path panicked, and none ran the action without admitting it. The weak points were the words of the `500`, which did not say whether the call ran, and the single five-second try at keeping an answer whose call had already run.

**Reproduction.** Tests write one store from eight connections at once, on an on-disk database under the system's temporary folder (Linux's own disk in WSL, never `/mnt/c`). Against the code before this change, 20 runs:

- activity history, approval queue, held requests, durable queue: failed in 20 of 20 runs each, between 4 and 84 of 96 writes refused with "database is locked".
- sign-in store, approved results: passed. They write with single statements, which wait.
- kept answers: passed alone, with 8, 32 and 128 connections arriving at once. A disk stalled for longer than the wait did not happen here. Its shape is shown by a test that holds the write from another connection and gives the store no wait.

**The second cause, seen while testing the fix.** With the fix in, a loop of the tests ran beside a workspace build. In 1 of 200 runs, 14 of 32 callers that arrived at once, each with a key of its own, were told the store was busy after waiting their whole five seconds. Nothing stalled: each write is made durable before the next begins (the rollback journal is synced, then the store, then the journal removed), which took about 17 ms a write on this loaded machine and more at moments, and SQLite's wait is not a queue: each waiter sleeps and asks again, so a waiter can be passed over. Thirty-two writers did not all fit in five seconds. So "busy past the wait" is not only a stalled disk; it is also what enough writers at once on a slow disk get. They now get the refusal that says so. How many writers fit is the wait divided by the time of one write.

**Decisions.**

- *One place begins a transaction.* `sqlite_writes` owns the wait (`wait_for_turn`), the write (`begin`, `begin_on`: `begin immediate`, where the busy handler applies and nothing has been read) and the read-only view (`begin_reading`). Every store in `corvid-runtime` begins through it, and a test fails when a source file calls rusqlite's `transaction()`, `transaction_with_behavior(` or `unchecked_transaction(` itself. The alternative, fixing the nine read-then-write sites by hand, leaves the tenth to be written the old way.
- *Busy past the wait is its own refusal.* `StoreProblem::Busy` is told from every other failure by SQLite's own code, not by its words. Both servers answer it `503 store_busy`, "the store that keeps answers for retried calls is busy, so this call was not run; send it again with the same `Idempotency-Key`". `503`, not `500`: nothing is broken, and the same call will succeed. It is true that the call did not run: `Busy` comes from the `begin` or from the commit, and a failed commit is rolled back when the transaction is dropped, so the key is not held (a test sends the refused call again and it is the first).
- *An answer is kept with more patience.* The call has run by then, so `answer` offers it to a busy store six times, five seconds each. A test makes the first try fail and the writer finish, without sleeping, through the connection's busy handler.
- *No write-ahead log in this change; it is the next thing to decide.* A log does not help the stalled disk that was first seen: one writer at a time still, waiting for the same sync. It does help the second cause, because a write then costs one sync and not several. Measured here, one run of each, 160 one-row writes from 8 connections on a loaded machine: rollback journal 17 ms a write; write-ahead log at the same durability 7 to 9 ms; write-ahead log syncing only at checkpoints 1 ms, which can lose the last writes when power is lost and so would let a kept answer be forgotten. It was left off here because it changes what is in a data directory: two more files beside each store (`-wal`, `-shm`) that a copy of the store must include; it does not work in a folder on a network, where the `-shm` file's shared memory is not shared; the mode stays in the file, so an earlier release opens the store in it too; and a built server opens and closes each store in every request, so an idle server would fold the log back into the store at almost every close. That is a change the stability page's rules cover, with its own proposal and release note. It is reported with these numbers.
- *The wait stays five seconds.* A longer wait holds a request open longer in the case where the answer is going to be "try again" anyway.
- *A test tells the fault from a slow disk by the time it took.* A write refused sooner than the wait was not let wait, which is the fault; the tests fail on it, naming how long it took. A write refused after the whole wait met a slow disk; the store tests send it again, as its caller would, and the kept-answers tests count it as a call told to come back, and still hold that no key runs twice. So a stalled runner no longer fails these tests, and the fault still does: against one store with its fix taken out, 12 to 19 of 48 writes were "refused after" 0.2 to 1.7 ms, in 3 of 3 runs.

**What was found on the way.**

- rusqlite gives every connection a five-second busy timeout when it opens it. The stores that never set one (sign-in, approved results, durable runs, RAG, `std.db`) were already waiting. `wait_for_turn` states the same wait in Corvid's source.
- The sign-in store's observation set-up began a plain transaction at every open. A test that opens a new sign-in store from eight places at once, 40 rounds, 5 runs, did not fail with it, so it was not at fault; it begins through the helper now for the same rule as the rest, and the sign-in store joined the stores opened at once.
- The existing test's own `unwrap` on `arrive` is what turned a slow disk into a failed build.

**Not fixed here, reported.**

- How many writers at once a store takes is the wait divided by one write's time; the write-ahead log would about double it at the same durability.
- An answer that still cannot be kept leaves its key reading as still running for ten minutes, after which a retry runs the action a second time.
- Every store other than the kept answers reports "busy past the wait" as a string with SQLite's words, so its callers cannot tell it from a broken store.
- `500 store_failed` carries the store's own error text to the caller.

**Proof.**

- `sqlite_writes::tests`: a write that reads first, begun through the helper, loses nothing from eight connections; the same write begun plainly is refused without waiting (this holds the reason the helper exists); busy is told from another failure; no store begins a transaction of its own (seen failing on `auth/observation.rs:21` and on `activity.rs:547` with each line put back).
- `sqlite_writes::every_store_is_written_at_once`: six stores, eight connections, six writes each; the activity and durable-queue tests also check that every write was counted.
- `answered_calls::tests`: one key on 8 and 32 connections at once is never first twice, and is first once unless a caller was told the store was busy; keys of their own each run or are told so; one key from 6 processes at once, 4 rounds, the same; a store held by another writer answers `503 store_busy` and keeps nothing; an answer is kept once the writer finishes; an answer never let in is `Busy` and its key stays held.
- `serve_retried_calls::a_keyed_call_to_a_busy_store_is_not_run_and_can_be_sent_again`: a real `corvid serve`, its store held by another connection: `503 store_busy` after the wait, nothing in the person's history, and the same call sent again runs once and is replayed after.
- `a_retried_call_is_answered_once_on_both_servers` now also sends the call to a busy store on both servers and holds that they answer alike and run nothing.
- The two groups (`sqlite_writes`, 11 tests; `answered_calls`, 18 tests) were each run 200 times in a loop from the built test binary, four test threads, both loops at once with a workspace check building beside them: 200 of 200 result lines `ok` for each, none failed. The whole `corvid-runtime` lib suite, once: 1279 passed, 3 failed, the same three `runtime::python_tests` that fail here before the change (this machine has no Python host set up for them).
- `cargo check --workspace --tests` passed.

**Not tested.** The built server's half of the both-servers test was not run here (a native build); CI runs it. Windows and macOS: nothing here was run on either, and the code has no branch for them. Two real servers writing one data directory under load, and a built server under load: the process test covers the kept answers only. A real disk stall: the refusal is tested by holding the write from another connection.

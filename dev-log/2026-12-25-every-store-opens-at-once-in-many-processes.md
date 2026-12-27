# Every store opens at once in many processes

## What was wrong

`an_approval_does_what_comes_before_it_once::the_same_request_sent_at_once_does_its_work_before_the_approval_once` failed on CI (#1335's run). One of two identical requests sent at once was answered `500 handler_failed`. Run locally it failed once in four runs. The built server's log said why: `the held requests did not open: ... duplicate column name: record_key`.

Two route runners opened a new held-requests store at the same moment. Each made the table, each saw that `record_key` was missing, and each added it. The second `alter table` failed.

Five more stores did the same: the activity store, the approval queue, the kept-token store, the durable queue and the key-value store. Each checked for a column and then added it outside a transaction. The key-value store went further and ignored every error from its two `alter table` calls, so a real failure to add a column passed silently.

## What changed

- **One way to make a store.** The new `corvid_runtime::sqlite_schema` has `prepare`, which makes and brings a store up to date in one `begin immediate` transaction with a five-second busy timeout, and `add_column_if_missing`. All six stores use them, so one opener at a time makes a store and the next one finds it made. A failure inside `prepare` is rolled back and reported. Nothing is passed over.
- **A durable queue from before idempotency keys opens again.** The test below found that a queue written before `idempotency_key` had a column could not open at all, on one thread or many: the unique index over that column was made in the first batch, before the column was added. The index is now made once, after the columns. This was wrong on `main` before this change.

## Decisions

- **The test's earlier store is today's store with the newer columns dropped** (`sqlite_schema::as_before`). That is the shape an earlier release left, and it needs no hand-written copy of each old table, which would drift.
- **One test per store, in one file beside the helper** (`sqlite_schema/every_store_opens_at_once.rs`). The held-requests store's opener is private, so its test stays in `held_requests.rs` and uses the same helper.

## Tested

- `sqlite_schema::every_store_opens_at_once`: five tests, one per store. Each opens the store from eight threads at once, twenty times from nothing and twenty times from an earlier store. With the five openers put back as they were on `main`, four of the five failed. The key-value store passed, because its errors were ignored. All pass after.
- `held_requests::tests::the_store_opened_at_once_from_many_places_opens_in_every_one`: the same test for the held-requests store. It failed before the first fix with `duplicate column name: record_key`.
- `sqlite_schema::tests::a_column_is_added_once_and_a_failure_changes_nothing`.
- `cargo test -p corvid-runtime --lib` (1055 passed) and `--tests`, including the durability corpus. `cargo check --workspace --all-targets` is clean.
- `the_same_request_sent_at_once_does_its_work_before_the_approval_once` passed six runs in six after the first fix. Before it, it failed one run in four.

## Not tested

- Stores opened by separate processes. The tests use threads, each with its own SQLite connection, which takes the same file locks a process does.
- PostgreSQL-backed stores, which are not part of this change.

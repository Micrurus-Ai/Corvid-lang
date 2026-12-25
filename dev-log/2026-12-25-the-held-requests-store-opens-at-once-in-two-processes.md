# The held-requests store opens at once in two processes

## What was wrong

`an_approval_does_what_comes_before_it_once::the_same_request_sent_at_once_does_its_work_before_the_approval_once` failed on CI (#1335's run). One of two identical requests sent at once was answered `500 handler_failed`. Run locally it failed once in four runs. The built server's log said why: `the held requests did not open: ... duplicate column name: record_key`.

Two route runners opened a new held-requests store at the same moment. Each made the table, each saw that `record_key` was missing, and each added it. The second `alter table` failed.

## What changed

`held_requests::open_store` now makes the store and brings it up to date in one `begin immediate` transaction, with a five-second busy timeout. A second opener waits for the first and then finds the column there.

## Found and filed

Five more stores add a column when opened, outside a transaction. They are filed as readiness item 330, with one shared way to make and upgrade a store as the stronger form.

## Tested

- `held_requests::tests::a_new_store_opened_at_once_from_many_places_opens_in_every_one` opens a new store from eight threads at once, twenty times. It failed before the fix with the same `duplicate column name: record_key`, and passes after.
- `the_same_request_sent_at_once_does_its_work_before_the_approval_once`: see the pull request for the runs after the fix.

## Not tested

The other five stores (item 330).

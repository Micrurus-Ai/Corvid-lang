# Undoing a delete on a numbered table is tested

Market-readiness item 385, found with #1276 (item 310).

## What was missing

A table that numbers its rows (`key id: Int numbered`) refuses `insert`, so undoing a delete is the one write that puts a row into it under a number of its own. On PostgreSQL the key is an identity column made `BY DEFAULT` so that this write is allowed; on SQLite the table is `AUTOINCREMENT`. Nothing held either, nor that the table's count stays ahead of the restored row.

## What changed

- New test file `crates/corvid-cli/tests/undoing_a_delete_on_a_numbered_table.rs`, one test per engine. Each runs the same requests on `corvid serve` and on a built server, each on a database of its own, and compares every answer and every stored row:
  - three cards are added (1, 2, 3);
  - card 2 (a middle row) is removed and the removal undone: card 2 is back with its number, title and column;
  - card 3 (the newest row) is removed and undone: back the same way;
  - the next card added is 4, not 2 or 3;
  - undoing that add removes card 4, and the next card added is 5, not 4.
- The PostgreSQL CI job runs the new test file with the other numbered-key tests.

## Decisions

- **No `setval` after undo writes a number.** On PostgreSQL an explicit value written to an identity column does not move its sequence. That is safe here: a numbered table refuses `insert`, so every number a row holds was handed out by the sequence, and the sequence only moves forward (a rolled-back number is skipped, not reused). A restored row's number is therefore never above the sequence's last value, and the sequence cannot give it again. The test deletes the newest row and undoes it to hold exactly that case. If a later change lets a numbered table take a number from anywhere else, it would need the sequence moved past it.
- **Test on the servers, not the driver.** Undo is reached through the activity feed of a server (`POST /__activity/<id>/undo`), so the test drives both servers, as `built_server_undo.rs` does.

## Found

No bug. Both engines and both servers already restore the row with its number and keep numbering after it.

## Tested

- `cargo test -p corvid-cli --test undoing_a_delete_on_a_numbered_table` in WSL, with `CORVID_TEST_POSTGRES_URL` and `CORVID_TEST_POSTGRES_SCRATCH_URL` set to a local PostgreSQL 16: both tests passed (2 passed), the PostgreSQL one on `corvid serve` and a built server.

## Not tested

- The test was not seen failing, because there was no bug to fix; it holds behavior that already worked.
- Two writers racing an undo against an `add` on PostgreSQL.
- The full CI suite has not run locally.

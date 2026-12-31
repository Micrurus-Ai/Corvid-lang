# A row read after an approval is the row as it is

## What it is

A request held for approval runs again from its start when it is approved. A read before the `approve`, of a table the request does not write, is made fresh. The same read after the `approve` was then answered from the request's record, with what was read when the request was asked. An account whose holder was renamed while the request waited was checked as the new name and paid as the old one. Found by reading, in a review of #1250, and shown here by a test.

The record names a call by what it is and by how many identical calls came before it. The fresh read was made without being counted, so the read after it took its place.

## Decisions

- **A fresh read is counted, and its answer replaces the earlier one in the record.** Counting alone would fix the fault above. Replacing also mends a second one: where the request writes the table between two approvals, the second approval's run is served its reads. It was served what was read when the request was asked, though the first approval's run had gone on from something newer, and it was refused as work that changed.
- **The rule for which reads are fresh does not change.** It is the one the owner approved on 2026-12-24 (`docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md`).

## Tested

On Linux:

- `an_approval_does_what_comes_before_it_once.rs`, seven tests, one of them new, on `corvid serve` and on a built server. The new one renames an account's holder while a request waits for the first of two approvals. On the code before this change `corvid serve` answers "checked Bea, paid Ama", and it stops there, so the old code was not tried on a built server, nor with a request that writes the table between its steps.
- `several_approvals_in_one_request.rs` and `serve_held_requests.rs`.
- The runtime's 42 tests whose names hold `held_`, one of them new.

## Not tested

The rest of the suite, before the pull request's own full run. PostgreSQL, Windows and macOS.

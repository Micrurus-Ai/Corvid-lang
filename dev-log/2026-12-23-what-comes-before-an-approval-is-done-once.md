# What comes before an approval is done once

Readiness item 247, the shared runtime part and the `corvid serve` half. Design: [an approval step runs once, and names who may approve it](../docs/proposals/an-approval-step-runs-once-and-names-who-may-approve.md), approved in writing by the owner on 2026-12-23. The built server's half is Mac's, next.

**What was wrong.** Each approval ran the held request again from its start, so whatever came before an `approve` ran again on every approval. A row written there was written again (six rows instead of three for a request with two steps). A model asked there was asked and charged again, and its new answer could make the approval fail with `409 approval_changed`.

**What.**

- `corvid_runtime::held_record`: a held request's record. Every run is bound to it. On the first run, every call runs and its result is written as it finishes. On an approval's run, everything before the last approved step is served from the record. A call there that the record does not hold is not made: the run stops with `RuntimeError::WorkBeforeApprovalChanged`, and the approver notes it. After the last step, calls run and are recorded, so a run that fails partway repeats only what did not finish when it is approved again.
- Calls are labelled exactly as the durable job journal labels them (`call/<kind>/<fingerprint>/<occurrence>`). The label function moved out of the job context into one `call_label`, which both use. An upload is fingerprinted by its recording form (name, media type, size, SHA-256), never its bytes.
- What is recorded: model calls and tool calls, through the journal's existing lookup, which now falls back to the held record outside a durable job; and table operations, reads included, through `recorded_table_op`. Inside an `atomic:` block, a table operation's answer waits on the transaction and is recorded only when the block commits.
- Reads: the proposal said reads run live. That breaks a request that reads a table and then writes it before an `approve`: run again, the read sees the request's own write. The new test caught it. On the approval's run, the request's `Ledger.all().count()` read 1 where it had read 0, and the write after it changed. Serving every read fixed that, but broke three tests in `serve_approval_as_shown`. There, a ticket changed or closed after the reviewer looked must still give `409 approval_changed`, or "not needed". So the rule is: before the last approved step, a read of a table the request wrote (on an earlier run) is served, and a read of a table it never wrote runs live, as its check. The proposal is corrected to match.
- `held_requests.sqlite` gains `held_calls` and a `record_key` column (added when missing, so a store written by an earlier release reads its requests with no record, and they run from their start). The record moves to the next step with `carry`, and goes with the last step that names it. `drop_record` forgets a record no request names. `sweep_records` removes, at start, records that no request names and that are more than an hour old.
- `approval_decisions::approve` answers `409 work_before_approval_changed` when the approver noted a refused call. The approval stays pending.
- `corvid serve` binds a fresh record to each run of an entry point behind `@approval`. It links the record when the request is held, and drops it when the request ends without waiting or joins an approval already waiting. It binds the held record on each approval's run. A request held without a record runs as before.

**Tested.**

- `crates/corvid-cli/tests/an_approval_does_what_comes_before_it_once.rs`, 4 tests, written to run on both servers (`BUILT_SERVER_HALF` is false until Mac's half lands). All 4 failed on the code without the change: 6 rows instead of 3, the restart case the same, no `held_calls` table, and `202` instead of `409`. All 4 pass with it.
  - Each row of a two-step request is written once.
  - A restart between the steps repeats nothing.
  - A request that joins a waiting approval keeps no record.
  - A program changed so that the work before a step would differ is refused, and nothing runs.
- `crates/corvid-driver/tests/held_record.rs`, 3 tests:
  - the provider is asked once, the tool runs once, and the usage ledger is charged once across three runs;
  - a changed call is refused, not made;
  - a run that fails after its last step, approved again from a store opened afresh, repeats only the failed call.
- Unit tests in `held_record.rs`: the modes, and an upload fingerprinted by its recording form. In `held_requests.rs`: the record on disk, carried and dropped; dropping and sweeping; a store from before records.
- `job_journal` (3), `several_approvals_in_one_request` (4) and the corvid-runtime library tests pass. The wider approval tests and `cargo check --workspace --all-targets` are listed in the pull request.

**Not tested.**

- A built server. Its half is next, and switches `BUILT_SERVER_HALF` on.
- Function-calling prompts before an `approve`. Their turns are now looked up in a held run, but no test drives one.
- The atomic-block path is exercised by the CLI test. A rollback that leaves nothing recorded is not tested on its own.

**Found.** A request asked again while its approval waits runs its work before the `approve` again before it joins: its own record is dropped, but the work happened. Filed for the readiness list in the pull request.

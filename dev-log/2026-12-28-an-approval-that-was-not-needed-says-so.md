# An approval that was not needed says so

**Date:** 2026-12-28. Issue #1542, found by an AI tester on the nightly of 2026-12-28. Design: [`docs/proposals/an-approval-that-was-not-needed-says-so.md`](../docs/proposals/an-approval-that-was-not-needed-says-so.md).

## What was wrong

Two people ask for the same loan to be marked lost, behind `@approval`. A reviewer approves the first, which deletes the loan, and then the second, whose request returns early and never reaches its `approve`. The reviewer is answered `status: "not_needed"`. The person who asked then read `GET /__approvals/<id>`:

```json
{"action":"MarkLost","ran":"yes","result":"There is no such loan","status":"denied"}
```

Nobody denied it, and it ran. The same on `corvid serve` and on a built server.

## Where it came from

The approval queue had four statuses and none for this ending. `approval_decisions::approve` recorded it with `BegunDecision::deny_after_running`, so the row was stored as `denied` with a reason. On 2026-12-17 `ran` was added so a reader could tell the three endings stored as `denied` apart, and the page a person sees read `ran`. The JSON kept the stored word, and so did everything else that read the row.

Reading every reader of that status found two more that were wrong:

- The record of the call (`/__activity`) never heard of the decision: `DecisionServer::reviewed` was called for an approval and a denial and not for this ending. The call's record said its review was still `pending` beside an execution that had succeeded.
- `corvid approvals explain` said "Denied ... refused by tom".

And one that was weak: `409 approval_already_decided` carried no sentence, so a reviewer's browser was shown the code itself as the page's text.

## What was built

- **One stored word.** `approval_queue::NOT_NEEDED` (`not_needed`). `ApprovalQueueRuntime::close_begun_as_not_needed_at` records it, with the audit event `not_needed` and the reason the queue already wrote. `BegunDecision::close_as_not_needed` replaces `deny_after_running`; it is the one place this ending is written, in the runtime, so `corvid serve` and a built server both get it. `audit_coverage` counts it as an ending.
- **Readers.** `whether_it_ran` reads `not_needed` as having run, and still reads an older row (`denied` with the reason) as having run. Both views of `GET /__approvals/<id>` carry the stored status, and a `detail` in words when it is `not_needed` (`NOT_NEEDED_DETAIL`, which names no argument, since the person who asked is not shown them). `browser_answers::approval_page` says the same sentence for `not_needed` and for an older `denied` row that ran, from one function.
- **The record of the call.** `approval_activity::Reviewed` (`Approved`, `Denied`, `NotNeeded`) replaces the `approved: bool` of `reviewed`, and `approve` now records `NotNeeded`. The activity page says "Not needed". The built server's implementation of `DecisionServer::reviewed` changed by its signature and the value it passes on, nothing else.
- **`409 approval_already_decided`** has a `detail` for each status, which is what `approval_pages::decision_page` already shows when there is one.
- **`corvid approvals explain`** says "Not needed: ... ran without reaching its approval when tom approved it".

## Decisions

- **Store the word, do not translate `denied` on the way out.** Every reader would need the translation, and the fault was readers that did not have it.
- **Rows already stored as `denied` stay.** The audit trail records what was written; a rewritten status would contradict its own `denied` event. They still read `ran: "yes"` and the same page.
- **No migration.** The `status` column is plain text with no list of values, so the table keeps its shape.
- **Who may record it is who may deny.** Recording goes through the queue's check for a denial, as before: the check for an approval refuses once the approval's time has passed, and this request has already run.
- **One new status.** An interrupted decision stays `denied` with `ran: "unknown"`.
- **A change of meaning.** `status` held `denied` where it now holds `not_needed`. Recorded under "What changed meaning" in `docs/releases/next-an-approval-that-was-not-needed-says-so.md`. The stability page gives a change of meaning to the owner; the pull request asks.

## Found and not fixed here

Reported to the lead session, not filed:

- The page after a button names the request by the form's words ("Accept is waiting for someone to approve it"), and the page it links to names it by the `approve`'s label ("Accept talk is waiting ..."). The approval does not keep the form's words, so the second page cannot say them.
- A reviewer's page shows `MarkLost(1)`: an id, not what it is. Decided for after the launch.

## Tested

On Ubuntu under WSL2, each once.

- **Before the fix,** `an_approval_that_was_not_needed_says_so.rs::a_request_that_ran_without_its_approval_reads_not_needed_on_corvid_serve` (new, a real `corvid serve` over a real database, the tester's steps) failed on the requester's read: `left: ("denied", "yes", "There is no such loan")`, `right: ("not_needed", ...)`.
- **After,** the same file, 2 of 2: on `corvid serve`, and the same fifteen steps on a built server with every status and body compared. It holds the reviewer's answer, the requester's read with its `detail`, the requester's page (the sentence, and none of "not approved", "did not run" or the status word), the reviewer's read, the record of the call (`not_needed`, the reviewer, `succeeded`), the `409` to a second approve and to a deny with its `detail`, the page a reviewer's browser gets for that, and that an approved request reads as before.
- `corvid-runtime` unit tests matching `approval`, `browser_answers`, `whether_it_ran` and `activity`: 115 passed. Among them `whether_it_ran::each_ending_says_whether_the_request_ran`, which now also closes one approval the old way (`denied` with the reason) in a store on disk and reads it back as `denied` and as having run; the audit event and coverage of a `not_needed` closing; that no second decision begins on it; the page for `not_needed` and for an older `denied` row; and the refusal's body.
- `serve_approval_as_shown` 4 (its not-needed test now holds `not_needed` for the reviewer's read, the requester's read and the second approve), `the_requester_can_read_their_own_approval` 2, `the_requester_reads_what_their_request_returned` 1, `serve_approver_page` 3, `a_route_and_an_approval_refuse_alike` 2, `two_servers_run_an_approved_request_once` 3, `serve_held_requests` 4, `serve_activity` 5, `an_approved_page_is_shown_as_a_page` 1, `a_request_asked_twice_waits_once` 1, `several_approvals_in_one_request` 4 (both servers).
- `corvid` unit tests matching `approvals_cmd`: 16 passed, with the new `approvals_explain_says_an_approval_was_not_needed`. `cargo check --workspace --tests` finished with no error.

## Not tested

- The activity page in a browser. Its script gained one entry in a table of words (`not_needed: "Not needed"`); no browser was driven. The JSON the page reads is held by the new test.
- A data directory written by a published release. The approvals table is not yet in `tests/compatibility/releases/`; the old row in the unit test is written by today's code through the path the old release used.
- An older server reading a `not_needed` row.
- macOS and Windows. The rest of the suite is left to CI, which the pull request asks to run in full.

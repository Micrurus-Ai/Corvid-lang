# A decision that cannot be recorded is not made

**What was weak.** Issue #640, part 3 (market readiness 146). When a reviewer approved or denied a request, `approval_reviewer::reviewer_of` wrote the decision to the access record and dropped the result (`let _ = auth.record_authorization_decision(...)`). With the record unwritable (a full disk, a broken file), the decision went ahead and nothing showed who made it. An approval exists to leave that record.

**What changed.**
- The decision is made only once it is recorded. If the write fails, `reviewer_of` refuses with `ReviewerRefusal::NotRecorded`: `500 approval_decision_not_recorded`, "this decision could not be recorded, so it was not made, and the approval is still pending; try again shortly". The cause goes to the server's log.
- A refusal that cannot be recorded is still a refusal, and now says so in the log (`record_authorization_decision_or_say_why`, from #956).
- The server's log line names the refusal's own code, not always `approval_queue_get_failed`.
- The function's doc comment lists the checks in the order they run since #947.

**Tested.**
- New `a_decision_that_cannot_be_recorded_is_not_made`: a real server, with a database trigger making only an allowed decision's record fail (signing in and refusals still write). The reviewer's denial is refused `500` with no cause in the answer. With the trigger dropped, the same reviewer denies it, so nothing was half-done. Against the old code the denial went through (`200`).
- Every `corvid-cli` test file that mentions `__approvals` (86 tests), the runtime's approval tests (60) and the server's approval unit tests (33).

**Not tested.** A built server, which does not serve approvals yet.

**What remains of #640.** Part 2, a clock that cannot be read, is planned for 0.2.7 (see the issue).

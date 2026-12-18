# An approval's failure keeps its cause in the log

**What was weak.** Issue #640, first of its three parts (market readiness 146). When the approval store failed, the approval endpoints put the store's own error into the answer: `"detail": e.to_string()` under `approval_queue_list_failed`, `approval_queue_get_failed` and `approval_transition_failed`, five places in all, and the runtime's `ReviewerRefusal::QueueFailed` did the same. That text can name files and internals ("unable to open database file: /srv/app/data/approvals.sqlite"). A route's failure has always gone through `public_failure`, which logs the full error and answers a fixed sentence.

**What changed.**
- `corvid_runtime::approval_reviewer::APPROVAL_STORE_FAILED` is the one sentence a person is told: "the approvals could not be read or saved; the server's log says why". `ReviewerRefusal::QueueFailed` answers it, and `log_detail()` gives the store's own words to whoever writes the log.
- In `corvid serve`, `store_failure` answers each approval-store failure with its code, that sentence and any extra fields (`handler_outcome`), and logs the cause through `log_internal_failure`, the same line a route's failure writes (`log_failure` now calls it).
- The error codes are unchanged; only `detail` changed.

**Not in this change.** The other two parts of #640: a clock that cannot be read is still taken as `0`, and a decision whose audit record cannot be written still goes ahead. They are independent and come as their own pull requests.

**Tested.**
- `a_store_failure_answers_without_the_stores_own_words` (runtime). It fails when `QueueFailed` answers its own `detail`, and passes with the fix.
- `a_store_failure_keeps_its_cause_out_of_the_answer` (`corvid serve`), for the endpoints' helper.
- The runtime's approval tests, the server's own approval tests and every `corvid-cli` approval test file (listed in the PR).

**Not tested.** A real store failure inside a running server; nothing in the test suite makes SQLite fail on demand.

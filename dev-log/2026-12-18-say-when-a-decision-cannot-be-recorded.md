# Say when a decision about access cannot be recorded

**What was weak.** Each time a server decides whether a person may use a route, it writes the decision to the access record. When that write failed, five places dropped the failure without a word: four in `crates/corvid-runtime/src/route_policy.rs` (a missing session, a bad CSRF token, an expired session, and every route's allow or refuse) and one in `crates/corvid-cli/src/serve_cmd/approval_reader.rs` (reading an approval). The request went on as decided, and nothing told the operator the record had a gap. Found while fixing #640.

**What changed.** `SessionAuthRuntime::record_authorization_decision_or_say_why` writes the decision and, when it cannot, writes one line to the server's log naming the route, whether the request was allowed or refused, its trace id and the cause. The five places call it. What the request does next is unchanged.

**What is not decided here.** Whether an allowed request should be refused when its record cannot be written. Both answers are reasonable, so under no hidden defaults the program should declare it; that is the proposal in `docs/proposals/when-a-decision-cannot-be-recorded.md` (#954), for the owner. Deciding an approval is settled separately: one that cannot be recorded is refused (#640, part 3, after #947 and #951).

**Tested.**
- New `a_decision_that_cannot_be_recorded_is_said_in_the_log` (`corvid-runtime`): with the record's table dropped, as a broken database file would leave it, the failure is reported with the route, the decision, the trace and the cause; a write that succeeds reports nothing.
- The runtime's auth and route-policy tests (66), and `corvid-cli`'s approval and sign-in test files (34).

**Not tested.** The log line inside a running server; the test calls the function that writes it. The new test cannot fail "before": the function is new, and the old code had nothing to call.

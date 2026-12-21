# A request with several approvals is approved one step at a time

Market readiness item 71. A request that reached a second `approve` could not be approved: approving the first re-ran it under an approver that answered yes to the one call shown, so the second was refused (`409 approval_changed`) and the only way out was to deny it. Before item 68 the second ran with nobody shown it. The proposal is `docs/proposals/several-approvals-in-one-request.md`.

**What happened before, checked 2026-12-21.** `corvid serve`: the reviewer of the first step was answered `409 approval_changed`, "it was approved as `First(4)` and now asks for `Second(4)`, which nobody was shown" (the test `an_approval_does_not_cover_a_second_approve` held exactly that). A built server answers from the same runtime code, so the same. `corvid run` asks each `approve` at the terminal in turn: `y y` printed "both steps ran", `y n` stopped at `Second`. `corvid test` with `approvals: approve all` and `deny all` passed both ways. Those two do not change.

**What changed.**
- Each `approve` a request reaches is a step. When the re-run has been answered yes to every step approved so far and reaches another `approve`, the approver (`granted_approval`) keeps it and stops the run there, the same way a first `approve` stops a request (`ApprovalQueued`), so nothing after it runs.
- `approval_decisions::approve` then holds the request for the next step, queues it as an approval that *follows* this one (`approval_queue::steps`, a new table `approval_steps`; same requester, tenant and policy, its own expiry), records this step as approved, and answers the reviewer `202` with `detail` and `next_approval`.
- Approving a later step reads every earlier step's call from the queue and grants them, in order, each once. An earlier step not approved refuses the run (`409 earlier_step_not_approved`); one reached with changed data is `409 approval_changed` naming that step.
- The requester's view of any step's address is the request's: the last step's `action`, `status`, `ran` and result, with `steps`. Their page says which steps were approved. A reviewer's view carries `follows` and `next_approval`. `whether_it_ran` reads an approved step with a later one as the later one's.
- An action's activity record moves to the next step (`approval_activity::waits_for_next_step`). The same request asked again while a later step waits joins it.
- The reviewer's page after approving a step says what the request now waits for.
- A built server: `HeldRun` carries every granted step and the next step's id to the runner's child run, and `GrantSeen` reports what the approver saw, the next step among it. No logic of its own.

**Decisions.** One step at a time, each its own approval, over asking for every approval up front (a later step's arguments are known only when the program reaches it) and over refusing a second `approve` at compile time (it would push the state between two decisions onto the author). Item 68's "once means once" changes meaning: the same call a second time is now the next step, shown to a reviewer, not a refusal. The same reviewer may approve every step; a declared rule for different reviewers is filed (248). What lies before an `approve` runs again on each step's run, as it did for one approval; filed (247), and the book says to read and check before approvals and write after.

**Found on the way.** The book's approvals chapter still said a built server does not draw the approval pages and answers a browser `501`; it has drawn them since 2026-12-19. Corrected. Filed 247, 248 and 249 (the built server's child run logs a stop at the next step as a failed approval).

## Tested

- `several_approvals_in_one_request::a_request_with_two_approvals_is_approved_step_by_step_on_both_servers`: the same 20 steps against `corvid serve` and a built server, each in its own directory over a real database, every status and body compared with ids and times taken out. Two payouts: one approved at both steps and paid once, the first step not asked again and nothing else left waiting; one denied at its second step, with nothing paid. Passed, with `the_requesters_page_says_which_steps_are_approved` (2 tests).
- `serve_approval_as_shown`: `an_approval_does_not_cover_a_second_approve` now holds the next step and its completion; the new `a_later_step_does_not_cover_an_earlier_step_that_changed` holds that a changed earlier step is refused by name with nothing refunded. 4 passed.
- **Seen failing first.** With the source changes reversed (`git apply -R`) and the new tests kept, `an_approval_does_not_cover_a_second_approve`, `a_later_step_does_not_cover_an_earlier_step_that_changed` and `the_requesters_page_says_which_steps_are_approved` failed (the first step answered `409 approval_changed`); with them applied, they pass. The comparison test was not run against the reversed source.
- `native_routes`' approval tests: `a_built_server_decides_an_approval_as_corvid_serve_does`, `a_built_server_queues_an_approval_and_holds_its_request_as_corvid_serve_does`, `a_built_server_shows_the_approval_pages_as_corvid_serve_does`. 3 passed.
- `corvid-runtime` lib: 873 passed (new: `granted_approval` 3, `approval_queue::steps` 2, and cases added to `browser_answers` and `approval_pages`). `corvid-vm` lib: 334 passed.
- `corvid-cli`'s binary tests with every serve approval test file (`a_request_asked_twice_waits_once`, `a_route_and_an_approval_refuse_alike`, `an_approved_page_is_shown_as_a_page`, `approver_cmd`, `declared_approval_risk`, `dev_sign_in_tenants_and_a_second_person`, `serve_actions`, `serve_activity`, `serve_approval_arguments`, `serve_approval_as_shown`, `serve_approver_page`, `serve_held_requests`, `several_approvals_in_one_request`, `test_never_waits_for_approval`, `the_requester_can_read_their_own_approval`, `the_requester_reads_what_their_request_returned`, `two_servers_run_an_approved_request_once`, `trace_diff`): 523 passed. `cargo check -p corvid-cli --tests` clean.
- `corvid run` and `corvid test` on a two-`approve` program, by hand, before the change: as described above.

## Not tested

- An action (not a route) with two `approve` statements: its activity record moving to the next step is written and compiled, not run by a test.
- Expiry of a later step, and a store failure between queueing the next step and recording this one: by reading only.
- A recorded trace of a stepped request replayed: not run. Each step's run records as a queued request does, which the trace tests cover for one step.
- `native_routes` beyond its approval tests, and the full workspace suite: not run locally (the disk had 6 GB free); CI runs them.

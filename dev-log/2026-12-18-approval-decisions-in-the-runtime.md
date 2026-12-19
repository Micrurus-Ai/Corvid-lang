# Approval decisions move into the runtime

**What changed.** What `corvid serve` answers at `/__approvals`, `/__approvals/<id>`, `/approve` and `/deny` now lives in `corvid_runtime::approval_decisions`. Listing, reading one as the reviewer or the requester, approving, denying, the refusals before a run, and keeping what an approved run returned are one copy in the runtime. A server gives the runtime what only it can do through one trait, `DecisionServer`: its queue and held-request store, how to run the held request under the one-call approver, and where activity is recorded.

`corvid serve` implements the trait in `serve_cmd/deciding_server.rs`, running the held request through the interpreter. Its handlers now read the request, call the runtime and write the answer; `approval_endpoints.rs` went from 681 lines to 272.

**Why.** A built server has to answer approvals the same way `corvid serve` does (the next slice). Two copies of these answers would drift, as the media-type map once did. With the answers in the runtime, the built server's runner only has to say how it runs its compiled handler.

**Decisions.** The process note that stops two reviewers deciding at once (`decision_claims`) stays in serve: only a server that takes several requests at once needs it. The answers are returned as a status and public JSON, the same shape the reviewer's refusals already had, so each server writes them its own way.

**Tested.** Two commits, each a pure move: `cargo check --workspace --all-targets` after each. Over the batch, serve's approval and activity tests: `a_request_asked_twice_waits_once`, `a_route_and_an_approval_refuse_alike`, `an_approved_page_is_shown_as_a_page`, `approver_cmd`, `declared_approval_risk`, `dev_sign_in_tenants_and_a_second_person`, `reference_app_writes`, `serve_actions`, `serve_activity`, `serve_activity_undo`, `serve_approval_arguments`, `serve_approval_as_shown`, `serve_approver_page`, `serve_held_requests`, `serve_smoke`, `test_never_waits_for_approval`, `the_requester_can_read_their_own_approval`, `the_requester_reads_what_their_request_returned`, `two_servers_run_an_approved_request_once`; the CLI's `approval` unit tests and the runtime's `approv` unit tests. All passed with no expected answer changed.

**Not tested.** The full workspace test suite ran only in CI. A built server does not serve approvals yet; that is the next slice, with one test that runs the same approval on both servers.

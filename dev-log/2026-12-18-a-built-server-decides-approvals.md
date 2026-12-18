# A built server decides approvals

**What changed.** `corvid build --target=server` no longer refuses a route or action behind `@approval`. A request that reaches `approve` is queued, its arguments held, and the caller answered `202` with the address to poll, into the same stores `corvid serve` uses. The built server hands `GET /__approvals`, `GET /__approvals/<id>`, `POST /__approvals/<id>/approve` and `/deny` to its runner, which checks the caller as serve does and answers from `corvid_runtime::approval_decisions`, the code serve answers with.

To run an approved request, the runner starts itself again with the held arguments and the one call the reviewer was shown. That run reads each handler argument from the held JSON, decides its `approve` statements with the one-call approver, and prints its answer and what the approver saw. The runner that started it awaits it, so `approve` is the same function on both servers: a run that fails leaves the approval pending and the request held, as under serve. Before running, the runner checks the held arguments still read against the program, the same way, so a changed program answers `409 held_request_changed`.

**Why.** Desktop assigned approvals in a built server next. A signed-in application with a reviewer step could not be deployed natively.

**Decisions.** The proposal (`docs/proposals/native-callers.md`, "How the runner decides") gives the alternatives. Splitting `approve` into a before and an after around the runner's `main` would give every server two halves to call in order, and would lose the pending approval when a handler failed, because the process ends before the decision is given back. Linking the runtime into the generated server would still need the runner to run the handler.

Moved into the runtime on the way, so both servers have one copy:
- an approval's activity records (`approval_activity`);
- the shape of a decided answer (`approval_decisions::decided`);
- the check that the requester may still make the request (`route_policy::authorize_stored_actor`);
- who may read one approval (`approval_decisions::read`).

**Found and filed.** Reading one approval answers a store failure with the store's own error text, which can name files. Every other approval answer gives a fixed sentence. Changing it changes an answer `corvid serve` gives, which this work must not, so it is filed on the backend roadmap and kept as it was, on both servers.

**Narrowed, refused by name.** A person's browser asking a built server for the reviewer's page, or deciding from it, is answered `501 page_answers_not_built`. The pages are drawn in `corvid serve` for now. Filed at the front of the native-callers item on the backend roadmap. A route that answers a stream behind `@approval` is refused at build, as before.

**Tested.**
- `native_routes::a_built_server_decides_an_approval_as_corvid_serve_does` runs the same steps against `corvid serve` and the built server and compares every status and body: listing, reading as the reviewer and as the requester, an unknown id, the refusals (no session, the requester listing or approving), approving a route and an action, approving twice, the requester reading the result, denying, and reading the denied one.
- `a_built_server_queues_an_approval_and_holds_its_request_as_corvid_serve_does` checks that a request queued by the built server is approved by `corvid serve`.
- The build-refusal test now checks that an action behind `@approval` is not refused.
- All 25 tests in `native_routes` pass.
- Serve's approval tests pass after each move into the runtime.

**Not tested.** No test covers a held run that fails on the built server, the `409 approval_changed` path there, or a program changed between holding and approving. Each goes through the same runtime code serve's tests cover, but the runner's child-process path is untested for these. The approval pages are not built on the built server.

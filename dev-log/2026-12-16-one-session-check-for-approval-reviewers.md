### A reviewer's session is checked by the step a route's is

**Why.** `corvid serve` decided who may approve or deny in `serve_cmd/approval_endpoints.rs`, which resolved the session and checked the CSRF token itself, with the cookie and header names written out a second time. A route's `requires` did the same two steps in `corvid_runtime::route_policy`. Two copies of an access check drift without anything failing (issue #639). A built server is also about to serve approvals (issue #662), and its runner could only have decided from a third copy.

**What changed.**
- `route_policy::verify_session` is the session and CSRF steps on their own. `enforce_session` is now that step followed by `authorize_actor`.
- `corvid_runtime::approval_reviewer::reviewer_of` decides who may decide an approval. It calls `verify_session`, then checks what only an approval needs: the approval's tenant, the role its source asks for, the `approvals.decide` permission, and that the reviewer is not the requester. Every outcome is audited as before.
- `ReviewerRefusal` holds each refusal's status (`status`) and JSON body (`public_json`). This is the one place to change those answers, for both servers.
- `enforce_approval_reviewer` in `serve_cmd/approval_endpoints.rs` reads the request's credentials and adapts the answer to axum.

**No answer changed.** The new test passes against the code before this change as well as after it.

**Found on the way, and filed.**
- The approval is looked up before the caller is known, so a caller with no session learns whether an id exists and how it ended (issue #663). Kept as it is here, since changing it changes answers.
- A caller who lacks the permission is told `insufficient authority` by a route and `reviewer lacks the approval's required role` by an approval endpoint. Both are 403. The wording belongs with the failure answers (issue #640).

**Three tiers.** The backend holds one check. The approver's page and a program that posts a decision are refused alike by it. An assistant is never a reviewer: the check accepts a session only, and a grant's bearer token is not read here.

**Proof.** `crates/corvid-cli/tests/a_route_and_an_approval_refuse_alike.rs` sends five bad requests (no session, an expired one, a revoked one, no CSRF header, a wrong CSRF token) to a route and to `/__approvals/<id>/deny` and compares the two answers with each other, then holds the approval-only refusals. It runs under `corvid serve`; a built server refuses a program with `@approval` at build until approvals are served there, and the test then runs against both. A unit test in `approval_reviewer.rs` holds each refusal's status and body.

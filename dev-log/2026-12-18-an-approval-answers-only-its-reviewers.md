# An approval answers only its reviewers

**What was weak.** Issue #663. `POST /__approvals/<id>/approve` and `/deny` looked the approval up before they checked who was calling. Anyone who could reach the server, signed in or not, was answered `404 approval_not_found` for an id that does not exist and `409 approval_already_decided` with the final `status` for one that does. So they could test whether an id exists and read whether it was approved, denied or expired. A session from another tenant was answered `403 cross-tenant approval`, which also confirmed the approval exists. `GET /__approvals/<id>` already refused such callers the same way whether or not the id exists.

**What changed.** `corvid_runtime::approval_reviewer::reviewer_of` now settles who is calling before it looks the approval up:
1. a server that signs nobody in, a missing or expired session, or a bad CSRF token: refused as before (`401`, `403`);
2. a caller whose roles grant no `approvals.decide`: `403` "reviewer lacks the approvals.decide permission";
3. only then the lookup. An approval of another tenant is answered `404 approval_not_found`, the same as an id that does not exist, and the refusal is still recorded in the audit log;
4. then, as before: already decided (`409`), the approval's own role (`403`), and the requester deciding their own (`403`).

A reviewer who may decide approvals in the tenant still learns that an approval was already decided, which they need.

**Meaning change.** A caller with no session asking to decide an approval now gets `401` where it got `404` or `409`; a session from another tenant gets `404` where it got `403`; a signed-in person without the permission gets the permission refusal where they got the role refusal. It goes in the release notes under "What changed meaning".

**Tested.** `a_route_and_an_approval_endpoint_refuse_the_same_requests_the_same_way` now holds that an unknown caller gets `401` for a decided approval and for a missing one, and that another tenant's session gets the same answer for an existing approval as for a missing one. Its last line used to hold the leak ("once decided, the id answers before the caller is known"), and failed against the fix; the new lines fail against the old code. The other approval tests and the runtime's approval tests pass (listed in the PR).

**Not tested.** A built server, which does not serve approvals yet (refused at build, by name).

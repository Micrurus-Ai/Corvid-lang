# A built server makes, lists and revokes a person's grants

From the list of what a built server does not do yet in [native callers](../docs/proposals/native-callers.md).

**What was missing.** A built server checked a grant an assistant presented, but a person could only make, list and revoke a grant under `corvid serve`. A program built for production needed a second server for that.

**What.**

- What the grant routes check and answer is now `corvid_runtime::delegation_grants`:
  - the label, and the lifetime against the source's `delegation: up_to` cap;
  - each action against its `assistants:` line and against what the person may call now;
  - the grant as it is shown;
  - revoking it, which ends any confirmation still waiting under it and records each as revoked.
- How an activity entry records a decided confirmation is now one method, `ActivityStore::decide_confirmation`.
- The runner answers the three routes when the server sets `CORVID_DELEGATIONS`. The built server hands them over only when the source declares the cap, as `corvid serve` serves them only then. It sends the body after the request's line, exactly as it arrived.

**Three tiers.** The grant routes are what a person uses to let an assistant act for them. A built server now has the person's half (making and taking back the grant) as well as the assistant's half (calling with it), so a production deployment needs no `corvid serve` beside it for assistants.

**Not yet one copy.** `corvid serve`'s `serve_cmd/delegations.rs` still holds its own copy of these checks. Moving it to call `delegation_grants` changes a file in the other session's area, so that session was asked first. Until that lands, the test below holds the two copies to the same answers.

**Tested.**

- `a_person_makes_and_revokes_a_grant_alike_on_both_servers`. The same calls go to `corvid serve` and to a built server, each with its own data directory, and every status and body is compared, with ids, tokens and times masked. The calls are:
  - a grant made;
  - not JSON, no label, no lifetime, beyond the cap, no actions, an unknown mode, an action not offered, `allow` beyond the source, an action the person may not call, nobody signed in, and no CSRF token;
  - each person's list;
  - the assistant's call with the token that server made;
  - another person's revoke, a revoke without CSRF, the revoke, the revoke again, the list after, and the assistant's call after.
- `delegation_grants`'s unit tests:
  - revoking a grant ends the confirmation waiting under it, records it revoked and refused, and traces both events;
  - a grant lists without its token, and as expired once past its lifetime.

**Not tested.**

- A `405` for a wrong method on `/__delegations` on both servers.
- The `delegation` trace events from a built server.
- A confirmation ended by a revoke on a built server. Only `corvid serve` makes confirmations today, and the unit test holds the shared code that ends them.

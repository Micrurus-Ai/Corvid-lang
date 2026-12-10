### One copy of the route policy check (native callers NC-1)

**Why.** A built server's route runner must decide a route's `requires` exactly as `corvid serve` does ([native callers](../docs/proposals/native-callers.md)). The runtime pieces already lived in `corvid-runtime`: session resolution, `authorize_route` and the CSRF check. The steps that combine them lived in `corvid-cli`'s `serve_cmd.rs`, where a compiled runner cannot reach them:
- resolving the cookie;
- checking CSRF on state-changing methods;
- reading roles fresh, authorizing and auditing the decision;
- checking a bearer grant.

**What changed.** A refactor with no change in behavior.
- **`corvid_runtime::route_policy`** holds the steps:
  - `enforce_session` covers a session caller, and `enforce_grant` a delegation grant;
  - `authorize_actor` reads the roles, authorizes and audits;
  - `requirement_summary` writes the audit's summary.

  They take the request's credentials as plain text and answer an `AuthorizedCaller` or a `PolicyRefusal` (its status and public message), so the functions hold no HTTP types.
- **`corvid serve`'s functions are now thin wrappers.** `enforce_route_policy`, `enforce_grant` and `authorize_stored_actor` map a refusal to the same `{"error": ...}` answer as before and build the handler's `actor` value as before. `authorize_actor` and `requirement_summary` left `serve_cmd.rs`.

**Found.** The approvals reviewer check (`enforce_approval_reviewer`) resolves the session and checks CSRF with its own copy of these steps, before its separation-of-duties checks. It moves onto `route_policy` with approvals in NC-5, where a built server needs it; the proposal's NC-5 slice covers it.

**Proof.** No behavior changed. `corvid serve`'s auth and route tests run unchanged against the moved code: signed in, signed out, too little authority, CSRF, delegation grants and durable runs.

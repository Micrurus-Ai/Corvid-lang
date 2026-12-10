### A built server runs signed-in routes (native callers NC-2)

**Why.** A built server refused every route that `requires` a caller, and every handler that reads its `actor`, so no signed-in application could deploy natively. The [proposal](../docs/proposals/native-callers.md) has the route runner decide through the runtime's one copy of serve's check, which NC-1 moved into `corvid_runtime::route_policy`.

**What changed.**

- **The runner checks the caller.**
  - When the matched route has a policy, `corvid_route_select` reads the request's credentials from the first line of standard input: the `Cookie` header and `X-CSRF-Token`.
  - It opens the session store under `CORVID_SERVE_DATA_DIR` and calls `route_policy::enforce_session` with the route's policy, the identity's role permissions and `CORVID_CSRF_SECRET`.
  - A refusal prints serve's `{"error": ...}` body and exits with `UNAUTHENTICATED_EXIT` or `FORBIDDEN_EXIT`, which the wrapper answers as 401 or 403.
- **The handler's `actor` is the verified caller.** `corvid_route_actor` builds the record from the session alone (`id`, `tenant`, `display_name`, `roles`, `permissions`) and decodes it through the `actor` type's plan, as `path` is decoded. A route runner build no longer refuses that parameter as an unchecked `Caller` (`native_ability_for_route_runner`). An action's `Caller` still is, until NC-4.
- **One source for each piece the runner needs.**
  - The roles' permissions come from `IdentityDecl::role_permissions`, which serve now uses too.
  - Serve's source reader moved to `corvid_driver::declared_identity`, and the build passes the permissions into the route table (`RunnerIdentity`).
  - The cookie names, the CSRF header, the store's file and the cookie parsing are `route_policy`'s, used by both servers.
  - The wrapper renders the refusal exit statuses from the runtime.
- **Required at start, never defaulted.** A built server with signed-in routes refuses to start without `CORVID_SERVE_DATA_DIR` or `CORVID_CSRF_SECRET`, naming the one missing. One process per request cannot share an in-memory session store, and every runner must check the tokens the others issued.
- **The wrapper's own CSRF check now guards only a program served by its entry agent.** That check used its own header and token scheme. A program with routes is checked by each route's policy, as under serve, which checks CSRF only on signed-in routes.

**Found and fixed.** A stream route that refused its request before streaming, with a bad path parameter's 400 (since NR-4a) or now a 401 or 403, had the refusal's JSON passed on as a `200 text/event-stream` body. The wrapper now answers a stream that does not open with an `event:` frame by the runner's exit status, as any route's refusal is answered.

**Design.**
- Credentials travel on standard input, not in the environment, where other tools of the same user could read them.
- The runner enforces through the runtime's copy, rather than a second copy in the generated server, which cannot open the session store.

**Three tiers.** Backend: a signed-in application deploys natively, with the same authorization decisions and audit records. Frontend: the same session cookie, CSRF token and 401/403 bodies. AI: a person's assistant using the app through its routes is checked by the same rules.

**Proof.** `crates/corvid-cli/tests/native_routes.rs`, with one session store shared by `corvid serve` and the built server. They give the same status and body for:
- signed out (401), on a plain route, a POST and a stream route;
- signed in, with the `actor` record checked field by field;
- a signed-in caller without the permission (403);
- a missing CSRF token (403);
- a stream route's bad path parameter (400).

The built server also refuses to start without `CORVID_SERVE_DATA_DIR`, naming it.

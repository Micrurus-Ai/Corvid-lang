# Native callers: signed-in routes, approvals and actions in a built server

**Status:** proposed 2026-12-10 by the Mac session. No grammar change. Takes up what [native route handlers](native-route-handlers.md) filed as "waiting on native callers": `requires` and sessions, `@approval`, and actions.

## The problem

A built server (`corvid build --target=server`) now runs a program's routes natively: typed parameters and bodies, JSON, HTML and streams, traces (NR-1 to NR-5). It still refuses at build, by name:
- every route that `requires` a signed-in caller;
- every route behind `@approval`;
- every handler that reads its caller (`actor`).

It also serves none of the program's sign-in routes or actions. Native code refuses any agent that takes a `Caller` (`CallerNotNative`). Yet the applications Corvid is for are signed-in applications: a board whose cards belong to a team, a refund that a manager approves, an assistant acting for one person through declared actions. Today none of them can be deployed as a built server, and the defining advantage, people and assistants using the same typed actions, stops at `corvid serve`.

## How `corvid serve` does it

The decisions already live in `corvid-runtime`:
- `SessionAuthRuntime` resolves a session cookie, checks tenant membership and reads an actor's roles;
- `authorize_route` checks a `requires` policy;
- `verify_csrf_double_submit` checks a state-changing request.

`corvid-cli` holds the glue:
- `serve_auth::context` turns the `identity` block into an `AuthContext`;
- `enforce_route_policy` and `authorize_actor` apply a route's policy to a request;
- `serve_auth::routes` serves `/auth/{provider}/login`, `/callback`, `/logout` and `/session`;
- the approval queue and the `/__approvals` routes;
- `serve_cmd/actions.rs` serves `POST /actions/<name>`.

## The design, in a realistic program

```corvid
identity:
    provider google
    provisioning:
        first_login: invited
    roles:
        manager: [approve_refunds]

server desk:
    route GET "/refunds/{id: Int}" -> json Refund requires authenticated:
        return find_refund(path.id, actor.tenant)

    route POST "/refunds/{id: Int}/approve" -> json Refund requires permission(approve_refunds):
        return approve_refund(path.id, actor)
```

```sh
corvid build src/desk.cor --target=server
CORVID_SERVE_DATA_DIR=/var/lib/desk CORVID_CSRF_SECRET=... target/server/desk_server
```

- **The runner decides, through the runtime's one copy.** The wrapper is standalone generated code and cannot open the session store. The route runner can: it links the runtime. So the runner enforces a route's policy, and the glue that serve's `enforce_route_policy` and `authorize_actor` hold today moves into `corvid-runtime` (`route_policy::enforce`). Serve calls it there, and so does the runner, so the two servers cannot decide differently. A refusal is a 401 or 403 with serve's body: the runner prints it and exits with a status the wrapper maps, as a 400 is mapped today.
- **The caller's credentials travel on standard input, not the environment.** The session cookie, the CSRF cookie and header, and an `Authorization` bearer grant are written to the runner's standard input as one JSON line before any body. A process's environment can be read by other tools of the same user, and its length is limited; a pipe is neither.
- **Sessions are durable, by declaration.** One process per request cannot share an in-memory session store. A built server whose program declares `identity` refuses to start unless `CORVID_SERVE_DATA_DIR` names the directory of its durable store (`auth.sqlite`, beside `approvals.sqlite`). That is the variable `corvid serve` reads, so one deployment setting serves both. It also refuses to start unless `CORVID_CSRF_SECRET` is set, since each runner must check the tokens the others issued. Both refusals say what is missing. This follows the rule on consequential policy: no silent in-memory fallback.
- **Signing in.** The login routes move with their glue into `corvid-runtime`, and the runner serves them in its own mode, for the provider the program declares. The development sign-in page stays a `corvid serve` feature: a built server is a deployment, and it refuses `--dev-sign-in`.
- **The caller is a value native code holds.** A handler's `actor`, and an action's `Caller` parameter, become a native record with the five fields serve fills: `id`, `tenant`, `display_name`, `roles` and `permissions`. It is built from the verified session and never read from the request. `CallerNotNative` is lifted, with the action policy check `corvid serve`'s interpreter makes on each call (B10) done natively.
- **Approvals and actions.** An `@approval` route queues its approval in the program's durable queue and answers 202 with the approval id, as serve does. The `/__approvals` routes and `POST /actions/<name>` are served through the runner, from the same lifted code.

## Alternatives considered

- **Enforce in the generated wrapper.** It would need its own session store reader, role evaluation and tenant check: a second copy of the most security-critical code in the language. The wrapper already carries a CSRF check copied from the runtime ("mirrors `corvid-runtime::auth::csrf`"); this design removes that copy instead of adding more.
- **One long-lived native process holding sessions in memory.** That changes the per-request isolation every slice so far relies on, and loses the sessions on restart. A process pool is filed as performance work in native route handlers; it would still use the durable store.
- **Pass credentials in environment variables.** Rejected above: other processes of the same user can read them.

## Across the tiers

- **Backend:** a signed-in application deploys as one native server, with the same authorization decisions, audit records and 401/403 answers as development.
- **Frontend:** the sign-in flow, the session cookie, the CSRF token and the TypeScript client's typed failures work the same against either server.
- **AI:** an assistant acting with a delegation grant calls a deployed app's declared actions under the same `requires` and `@approval` as a person. This is the defining advantage, carried to production.

## Slices

- [x] **NC-1. One copy of the route policy check.** Done 2026-12-10. Move `enforce_route_policy`, `authorize_actor` and `AuthContext`'s policy translation into `corvid-runtime` (`route_policy`), with serve calling them. This is a refactor with no behavior change, held by serve's auth tests.
- [x] **NC-2. Signed-in routes in a built server.** Done 2026-12-10.
  - The durable store and CSRF secret are required at start.
  - Credentials reach the runner on standard input, and the runner enforces through `route_policy`, answering 401 and 403 as serve does.
  - The handler's `actor` is a native record.

  Tests: one program on both servers, with a session seeded in the shared store, gives the same answers signed in, signed out, with too little authority, and without a CSRF token.
- [x] **NC-3. Signing in.** The login routes move into `corvid-runtime`, and the built server serves them through the runner. Tests: a full login against a local provider stub, on both servers. In three steps:
  - [x] **NC-3a. The sign-in answers without HTTP types.** Done 2026-12-10. `serve_auth`'s login, callback, logout and session handlers mix axum extraction with the decisions they make. The decisions move into `corvid_runtime::sign_in`, with `AuthContext`'s translation of the `identity` block, the PKCE and state material, provider resolution, identity resolution and the provider gateway. They take a plain request (method, path, query, cookies, `Host`) and give a `SignInAnswer` (status, `Location`, `Set-Cookie`s, body). Serve's axum handlers become adapters. The development sign-in page stays in `corvid-cli`, since a built server refuses it. This is a refactor: one commit per module moved, serve's auth tests unchanged.
  - [x] **NC-3b. An answer with headers from the runner.** Done 2026-12-10. A route's answer so far is a body and an exit status. A sign-in answer is a redirect with cookies. The runner, run in sign-in mode for `/auth/...`, writes the `SignInAnswer` as one JSON envelope, and the wrapper relays its status and headers, taking only `Location` and `Set-Cookie`, never a header the runner names freely.
  - [x] **NC-3c. The built server serves sign-in.** Done 2026-12-10, except the full login against a provider stub, filed on the roadmap for both servers. `/auth/{provider}/login`, `/callback`, `/logout` and `/session` run through the runner. Provider credentials are read from the environment at start, as serve reads them, and a missing one refuses to start. Tests: a full login against a local provider stub on both servers, and the new session used on a signed-in route.
- [ ] **NC-4. `Caller` values and actions.** `CallerNotNative` is lifted, the action policy is checked natively, and `POST /actions/<name>` is served.
- [ ] **NC-5. `@approval`.** The 202 answer, the durable queue and the `/__approvals` routes. The reviewer check (`enforce_approval_reviewer`) still carries its own copy of session resolution and the CSRF check, and moves onto `route_policy` here.

## Not in scope

- A pool of long-lived runner processes.
- The development sign-in page in a built server, which stays refused.

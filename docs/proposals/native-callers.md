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
- **Signing in.** The login routes move with their glue into `corvid-runtime`, and the runner serves them in its own mode, for the provider the program declares. The development sign-in page was at first a `corvid serve` feature only. A built server did not in fact refuse `--dev-sign-in`: it ignored the flag and answered `/auth/dev` with 404. Since 2026-12-21 a built server started with `--dev-sign-in` serves the page by `corvid serve`'s rules, and refuses an argument it does not take ([a built server signs in for development](a-built-server-signs-in-for-development.md)).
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
- [ ] **NC-4. `Caller` values and actions.** `CallerNotNative` is lifted, the action policy is checked natively, and `POST /actions/<name>` is served. Designed in "Actions in a built server (NC-4)" below, in three steps:
  - [x] **NC-4a. A `Caller` checked natively.** Built 2026-12-10; its end-to-end parity test comes with NC-4b, since a built server refuses a program with actions until it serves them. An action that takes a `Caller` checks its `requires` against it on entry, as the interpreter checks every call (B10), and a caller without the authority stops the run with `insufficient_authority`. A route runner build stops refusing `Caller` parameters.
  - [x] **NC-4b. `POST /actions/<name>`, and what a person sees of it.** Built 2026-12-15. What it found and settled is under "What building NC-4b settled" below.
    - A signed-in caller's JSON or form input, decoded by the rule the contract publishes, runs the action and answers as serve does.
    - Each signed-in call is recorded in the activity store (`corvid_runtime::activity`, `activity.sqlite` beside the sessions), from its request to its outcome, as serve records it.
    - The person's feed, `GET /__activity` and `GET /__activity/<id>`, is answered through the runner, from the same store. Its decisions move out of `serve_cmd/activity_log.rs` into the runtime, as the sign-in answers did in NC-3a.

    The features below are refused at build by name until their own steps.
  - [x] **NC-4c. Assistants' grants.** Built 2026-12-16; a grant that needs the person's confirmation is `501 confirmations_not_built`, since `/mcp` is not served. A bearer grant calls an action its source offers with `assistants: allow`, through `route_policy::enforce_grant`, as `/actions/<name>` does under serve, and its activity names the assistant that asked.
  - [x] **NC-4d. Undo.** Built 2026-12-18 (#950); `built_server_undo` runs the same undo, conflict and refusals on both servers. A reversible action's run records the rows it changes (`change_log`) in native code. `POST /__activity/<id>/undo` restores them, refusing a row changed since, as serve does.
- [ ] **NC-5. `@approval`.** The 202 answer, the durable queue and the `/__approvals` routes. Designed in "Approvals in a built server (NC-5)" below, in four steps:
  - [x] **NC-5a. One reviewer check.** Done 2026-12-16. Who may decide an approval is `approval_reviewer::reviewer_of` in the runtime, on `route_policy::verify_session`, the session and CSRF steps a route takes. Every answer under `corvid serve` is unchanged.
  - [x] **NC-5b. Queueing and holding, in the runtime.** Done 2026-12-16. The approver that queues (`queue_approver`), the `202` and `403 approval_required` answers (`approval_answers`), and the held-request store (`held_requests`) are in `corvid-runtime`. Serve adapts. No behavior change.
  - [x] **NC-5b2. The runner queues and holds.** Done 2026-12-18 with NC-5d. Built 2026-12-16 on a branch that waits for NC-5c and NC-5d: a built server that queued approvals it could not answer for at `/__approvals` would name an address it does not serve. The runner's table carries the route's `@approval`; the runner keeps the handler's arguments as public JSON before the handler runs; a compiled `approve` in a route's request is decided by `queue_approver`, held through `held_requests` and answered through `approval_answers`. Test: a built server queues, and `corvid serve` on the same data directory reads the same record and approves and runs the held request. Routes and actions both. `docs/reference/cli.md` still says a built server refuses `@approval`; it changes with NC-5d, when this merges.
  - [x] **NC-5c. Deciding, in the runtime.** What `/__approvals`, `/__approvals/<id>`, `/approve` and `/deny` answer moves into `corvid-runtime`, taking "run the held request" from the server that calls it. The one-call approver and the kept results move with it. Serve adapts. No behavior change. Planned 2026-12-17. Each step is its own commit, a pure move, with `cargo check --workspace` after each and serve's approval tests over the batch:
    1. `serve_cmd/granted_approval.rs` (the one-call approver) becomes `corvid_runtime::granted_approval`.
    2. `serve_cmd/approved_results.rs` (the kept results and their store) becomes `corvid_runtime::approved_results`.
    3. The decisions become `corvid_runtime::approval_decisions`: approve, deny, read one and list. Each returns an answer as a status and public JSON, the shape `approval_reviewer::ReviewerRefusal` already has.
       - What only a server can do, it is given through one trait, `DecisionServer`: verify the reviewer from the request's headers; tell whether the requester may still make the request; run the held request under the one-call approver and give back its encoded answer or its public failure; and record activity.
       - `corvid serve` implements the trait over `ServeState`, running the held request through the interpreter. A built server's runner implements it over its route table, running the handler it was compiled with.
       - Serve's handlers become: read the request, call the runtime, write the answer. Its own process note (`decision_claims`, `begun_decision`) stays in serve, since only a server that takes several requests at once needs it; the runner's server keeps the claim around the runner it starts.
    4. NC-5d then builds the runner's `DecisionServer` and serves the routes.

    Done 2026-12-18: steps 1 and 2 landed earlier; step 3 landed in two commits, approve and deny first, then list and read. Serve's `approval_endpoints.rs` went from 681 lines to 272, and serve's `DecisionServer` is `serve_cmd/deciding_server.rs`.
  - [x] **NC-5d. The built server serves approvals.** Done 2026-12-18 for the JSON answers: `a_built_server_decides_an_approval_as_corvid_serve_does` runs the same listing, reading, refusals, approvals and denial on both servers and compares every status and body. The pages are open (below). The build refusals for `@approval` are lifted. The runner queues, holds, lists, reads, denies and runs an approved request. `a_route_and_an_approval_refuse_alike` and serve's approval tests run against both servers.

    **How the runner decides (planned 2026-12-18).** The built server does not link the runtime; it hands `/__approvals`, `/__approvals/<id>`, `/approve` and `/deny` to its runner, as it hands it sign-in and the activity feed. The runner checks the reviewer (`approval_reviewer::reviewer_of`) or the requester, and answers from `approval_decisions`, through a `DecisionServer` over its route table and data directory.
    - **Running the held request.** `approve` awaits `DecisionServer::run` and then records the decision. A compiled handler runs inside the runner's own `main`, which `approve` cannot call back into, and a handler that fails stops the process before a decision could be given back. So the runner runs the held request by starting itself again, as a child, with the held arguments and the one call the reviewer was shown. The child reads each handler argument from the held JSON in order, where a request reads its path, query, body and caller, decides its `approve` statements with `GrantedApprover`, and prints the encoded result and what the approver saw. The parent awaits it, so `approve` is the same code `corvid serve` runs: a child that fails is `Ran::Failed`, and the approval stays pending with the request held, as under serve.
    - **Alternatives.** Splitting `approve` into before and after the run, with the runner's `main` in between, gives two halves every server must call in order and loses the pending approval when the handler fails, since the process ends before the decision is given back. Linking the runtime into the generated server would let the server decide, but it would still need the runner to run the handler, and it would make the server a second program that knows the runtime.
    - **Narrowed, refused by name:** a person's browser asking for the reviewer's page or the decision page is answered `501 page_answers_not_built` until the approval pages move into the runtime (filed on the backend roadmap). The JSON answers are complete. Widened 2026-12-19: the pages moved into `corvid_runtime::approval_pages`, and a built server shows them.

## Actions in a built server (NC-4)

An action is the defining advantage in Corvid: one typed definition that a page, the backend and an assistant all call. Under `corvid serve`, `POST /actions/<name>` does the following, in order:
- checks the action's `requires`, from a session or an assistant's grant;
- decodes the input by the rule the contract publishes (`corvid_types::action_input`): one parameter of a declared type is the whole input, anything else is one field per parameter, as JSON or a form;
- records the `action` event, runs the body, and answers.

An action that takes a `Caller` parameter has its `requires` checked against that caller on every call, including a call from another action or route (B10). Native code refuses any agent that takes one (`CallerNotNative`).

- **A `Caller` is the record NC-2 already builds.** `Caller` and a route's `actor` are one type (`Type::actor()`): `id`, `tenant`, `display_name`, `roles`, `permissions`. It holds the caller's roles and permissions as the session read them. Native code decodes it from the verified caller through its plan, and it is never read from the request.
- **The check is made where the action begins.** An action agent with a `Caller` parameter starts with a runtime call that holds the caller's roles and permissions against the action's `requires`, the same comparison `route_policy::authorize_actor` makes. A caller without the authority stops the run with a new typed stop, `TypedStop::InsufficientAuthority`. It answers `403 insufficient_authority` with the sentence `corvid serve`'s mapping gives, through the stop path NR-4b built. Checking at the callee's entry covers every caller (a route, another action, a page) with one check, where checking at each call site would need one per call.
- **The endpoint runs through the route runner.** The wrapper treats each action as a route at `POST /actions/<name>`, with the action's policy and an input decoded by the action rule. The table carries whether the input is whole or one field per parameter. The input decoding is the public JSON decoding routes use, so the contract and both servers agree.
- **What a person sees.** Under serve, every signed-in action call is recorded as an activity, which is the person's view of what they and their assistants did. A built server records the same entries in the same store and answers the same feed, so a deployment never runs an action its person cannot see (NC-4b).
- **Refused at build, by name, until their own steps:**
  - a `durable` action (run receipts and resumption, durable action runs);
  - `retries answered for:` (idempotency keys and their store);
  - `@approval` on an action (NC-5);
  - a program whose pages render `form_for` or `button_for`, whose form posts serve answers with a page, which a built server cannot render yet.

  Each refusal names the feature, and `corvid serve` still runs the program.
- **Not a built server's: `/mcp`.** An assistant reaches a deployed built server's actions through `/actions/<name>` with a grant (NC-4c). The `/mcp` endpoint, the confirmation flow for `assistants: confirm`, and the discovery document stay `corvid serve`'s until filed work brings them.

**What building NC-4b settled.**
- *A reversible action is not refused.* Undo restores table rows, and native code refuses every table operation, so a compiled action changes no row and its entry never offers an undo, as under serve for an action that wrote nothing. The refusal would have turned away every action that calls no tool. Undo in a built server (NC-4d) comes with native tables.
- *What serve does for one call and a built server does not is refused for that call, by name.* An assistant's grant (`Authorization: Bearer`), a run receipt (`Prefer: respond-async`) and a page in answer to a browser's form are each answered `501` with a code of their own before the action runs. A program is not refused at build for them, because the same action is still called by a signed-in person's JSON client.
- *The server ends the record of a run it stops.* A runner that is stopped for running past the server's time cannot end its own entry, and a person would read the call as still running. The runner names the entry to the server on standard error, and the server ends it, only while it is still pending, with the sentence it answered the caller.
- *The compiled caller check never ran.* NC-4a's check looked for the caller parameter by its type, after a pass that gives a `Caller` a record of its own. Fixed by reading which parameters are callers from the program as checked. Nothing could reach the gap before this step.
- Still to do, each refused by name today:
  - [x] An assistant's grant (NC-4c), done 2026-12-16.
  - [x] The routes a person makes, lists and revokes a grant with (`/__delegations`), done 2026-12-22. What they check and answer is `corvid_runtime::delegation_grants`; the runner answers them under `CORVID_DELEGATIONS`, and `a_person_makes_and_revokes_a_grant_alike_on_both_servers` sends every refusal to both servers.
  - [x] The confirmation a `confirm` grant asks for, and `/mcp` with it, done 2026-12-23 ([built servers serve assistants](built-servers-serve-assistants.md)). `an_assistant_reaches_the_same_tools_on_both_servers` sends both servers the same calls, every refusal and decision included.
  - [ ] A run receipt and the run's progress (`Prefer: respond-async`, `/runs/<run>`), for any action and for a durable one.
  - [x] `retries answered for:` and its store of answers, done 2026-12-22 (#1166, and #1188 for a server that keeps nothing). A keyed call to an action that answers a stream is refused, `400 retry_key_on_a_stream`; `corvid serve`'s half of that refusal is still open.
  - [x] An action that answers a stream, recorded by how its stream ended, done 2026-12-22 (#1175).
  - [ ] A page in answer to a browser's form, with the built server's pages for failures.
  - [ ] `/mcp` and the confirmation routes, designed in [a built server serves assistants](built-servers-serve-assistants.md). (`POST /__activity/<id>/undo` is served, NC-4d.)
  - [ ] A form whose record holds a field no text can carry is refused at that field, before the refinements of the fields ahead of it are held; serve holds them in order. Both refuse the form; they can name different fields.

**Alternatives considered.**
- *Check the caller at each call site.* That needs one check per call, and it misses a call made through a stored function value.
- *A distinct native `Caller` type.* `Caller` already is the actor record, and a second shape would need a second decoder and a second check.
- *Refuse every program with actions until all of the above ships.* That leaves the defining advantage unusable in a built server for longest. A plain signed-in action, the common case, ships first, and the rest is refused by name.

## Approvals in a built server (NC-5)

Under `corvid serve`, a request to a route or action behind `@approval` runs until it reaches `approve Label(args)`. Then:
- the approval is written to the durable queue with what the source declared (`role`, `risk`, `data`, `expires_ms`, `max_cost_usd`, `irreversible`), the requester and their tenant, and the arguments a reviewer will be shown;
- the request is held: its handler's name and its arguments as public JSON, beside the queue;
- the caller is answered `202` with the approval's id and the address to poll.

A reviewer reads the queue at `/__approvals`, and approves or denies. Approving checks the requester can still make the request, runs the held request under an approver that says yes to the one call the reviewer was shown, once, and records the approval only after the run succeeds. The requester reads the outcome, and what the request returned, at the address they were given.

A built server refuses a program with `@approval` at build. Its design:

- **One queue, one held-request store, one format, for both servers.** A built server writes `approvals.sqlite` and `held_requests.sqlite` in `CORVID_SERVE_DATA_DIR` exactly as serve does: the handler's name, and its arguments as the public JSON of their declared types. So a request held by one server can be approved by the other, as a session or a grant made under one is read by the other today. A deployment that moves from `corvid serve` to a built server keeps its waiting approvals.
- **The runner holds what it decoded.** A runner for an approval-gated entry encodes its handler's arguments to public JSON after decoding them and before the handler runs, through the encoders an answer uses. When `approve` is reached, the runtime queues the approval, writes the held request, answers `202` and ends the run. The compiled `approve` no longer ends such a run with a trap.
- **There is always a requester.** The compiler refuses a route that can reach `approve` without `requires authenticated` and a complete `@approval`, so the runner always has a verified caller to queue for. Should a request ever reach `approve` without one, the approver refuses and the answer is `403 approval_required`, as under serve.
- **An approved request runs in a runner of its own.** For `POST /__approvals/<id>/approve`, the runner checks the reviewer, reads the held request, decodes its arguments from the held JSON by the handler's current parameter types, and runs the handler under the one-call approver. A changed program refuses the run (`409 held_request_changed`), as under serve. The requester's authority is read fresh first, from the store, and never from the held arguments.
- **One decision at a time.** Serve keeps a claim per approval id in its process. A built server runs one process per request, so the server process keeps the claim, around the runner it starts. Two server processes on one data directory are not held apart by either server today; that is filed below.
- **The deciding answers are one copy.** Listing, reading, denying, the refusals before a run, and what an approved run answers move into the runtime (NC-5c). The server gives it one thing: how to run the held request. Serve runs it in the interpreter; the built server's runner calls its compiled handler.
- **Refused at build, by name:** an approval-gated entry with a `Secret` or an upload among its handler's arguments, which serve refuses to start with for the same reason: it cannot be held.
- **An action waits as a route does.** Its call's activity entry names the approval, pending, and its execution stays pending until the approval is decided, as `corvid serve` records it.
- **Refused at build, by name, until its own step:** a route behind `@approval` that answers a stream.
- **Refused for one request, by name, until built (shown since 2026-12-19):** the approver's page. A browser that asks `/__approvals` for a page, or posts a decision as a form, is answered `501 page_answers_not_built`, the answer an action's form post already gets. A program reads and decides as JSON.

**Alternatives considered.**
- *Hold the raw request (path, query, body) and replay it through the runner.* Less code in the runner, since the second run is the first run again. Rejected: it is a second held format. A request held under serve could not be approved by a built server, and the two stores would drift. It would also keep the request's text, where the typed arguments are what the reviewer was shown.
- *Queue in the runner, decide under `corvid serve` or `corvid approvals` only.* Ships sooner. Rejected as the design: the `202` names an address the built server would not answer. It is not offered as a step either, since a deployment would queue approvals nobody can decide where they were queued.
- *Run the approved request inside the server process.* The server has no compiled handlers; the runner has them all.

**Across the tiers.** The backend holds one queue and one held format. The interface's approver page reads it (under serve today, a built server when its pages are built). An assistant with a grant that calls an approval-gated action is answered `202` like a person, and its person or a reviewer decides; an assistant is never a reviewer, because the reviewer check accepts a session only.

**Found, and filed.**
- [ ] Two server processes on one data directory can each start a decision on the same approval: the claim is per process, in both servers. The queue's transition refuses the second record, but the held request may have run twice. Stronger: a claim taken in the approval store, in the transaction that reads the approval as pending, naming its owner; a claim whose owner died is shown as interrupted, never silently released. Issue #666.

## Not in scope

- A pool of long-lived runner processes.
- The development sign-in page in a built server, which stays refused.

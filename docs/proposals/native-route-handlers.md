# Native route handlers

**Status:** proposed 2026-12-09 by the Mac session; NR-1, NR-2 and NR-3 shipped 2026-12-09. No grammar change. Takes up the roadmap item "No route handler runs natively", filed while scoping NS-6c (a route that serves a stream natively), which waits on it.

## The problem

`corvid build --target=server` produces a server that runs none of the program's routes:
- The build drops every route handler agent before codegen (`build/mod.rs`), because those agents take HTTP context (path, query, body, caller) that only `corvid serve` supplied.
- The rendered wrapper (`server_render.rs`) answers only GET.
- For any path, the wrapper runs the program's entry agent with no arguments and answers `{"result": "<its printed output>"}`.
- A route's path and query are ignored: `/orders/7?status=late` and `/` give the same answer.

So a program's routes, with their typed parameters, their HTML pages and their JSON answers, run only under `corvid serve` on the interpreter. The built server's contract, its OpenAPI and its TypeScript client all describe routes the built binary does not have.

## The design, in a realistic program

```corvid
type OrderPath:
    id: Int

type OrderQuery:
    status: Option<String>

server shop:
    route GET "/orders/{id}" -> json:
        return find_order(path.id, query.status)

    route GET "/" -> html:
        return home_page()
```

```sh
corvid build src/main.cor --target=server
target/server/shop --listen 127.0.0.1:8080
curl 127.0.0.1:8080/orders/7?status=late     # the same JSON corvid serve answers
```

- **The binary is a route runner.** The server build keeps the route handlers and compiles a `main` that runs whichever route it is asked for, as the job runner does for jobs (native durable jobs ND-2):
  - a table of the program's routes, with each route's method, path pattern, handler, and parameter fields;
  - each argument decoded through its type's public JSON plan;
  - the result encoded through its plan.

  One process per request, as the server already runs its entry, so a crash is one request's 500.
- **One reading of request text.** `corvid serve` reads a path segment by turning its text into public JSON (`corvid_public_json::request_text::request_text_json`, by the field's `text_shape`) and then decoding that JSON by the field's type. The runner does the same in the runtime:
  - The wrapper hands the runner the route it matched, the raw path segments by name, and the raw query pairs.
  - The runtime builds each parameter record's JSON from the text by the table's shapes, and decodes it through the plan.
  - Query fields, with an `Option` left out and a `List` repeated, are read into JSON by one function in `corvid-public-json`. `corvid serve`'s `urlencoded_record` moves onto it, so the two servers cannot read a query differently.
  - A value that is not of its type is the same 400 with the same words on both: "`late` is not Int".
- **The same answers as `corvid serve`.**
  - A `json` route answers its result's public JSON with 200, as serve does, not the `{"result": ...}` wrapper.
  - An `html` route answers its text as `text/html`.
  - An unmatched path is 404 and a method the path does not declare is 405.
  - Failures use the shared envelope.
- **A program with no routes is unchanged.** One with no `server` block still has its entry agent run per GET, as today. One with routes is served by its routes only: the entry agent is not a catch-all.
- **Refused by name at build, never degraded:**
  - a route needing what native code does not run yet: `requires` and a caller (`CallerNotNative`, sessions);
  - `@approval`, an upload, a request body, `live`, a media response;
  - a `Stream` response (NS-6c), a `verified` route;
  - a parameter or result type with no native JSON form.

  The build names the route and the reason, and `corvid serve` still runs the program. Each is planned below or filed.

## Alternatives considered

- **Decode the request in the generated wrapper.** The wrapper is generic Rust that knows no types. Putting typed decoding there would be a second copy of the public JSON mapping.
- **Compile the routes into the wrapper as a library (cdylib) called per request.** It avoids a process per request, but a library serves one call at a time behind its lock, and a crash would take the server down. Per-process isolation is what the server already has. A long-lived runner process pool is a later performance step, not a semantic one.
- **Keep the entry agent as a catch-all beside the routes.** It is two answers for one path. A path the program does not declare is a 404 under `corvid serve`, and the built server should agree.

## Across the tiers

- **Backend:** the server a program builds runs the routes it declares, typed, at native speed, with the answers `corvid serve` gives.
- **Frontend:** the contract, OpenAPI and the TypeScript client describe the built server truthfully. A page's links to `/orders/{id}` reach a handler in production as in development.
- **AI:** an assistant calling a deployed app's routes gets the same typed answers whichever server runs it. Actions, which assistants use, follow with the caller (below).

## Slices

- [x] NR-1. GET routes with typed path and query parameters, answered as JSON or HTML:
  - the route runner and its table (codegen and runtime);
  - the shared query reader, with `corvid serve` moved onto it;
  - the build keeping handlers and refusing the rest by name;
  - the wrapper matching routes and answering as serve does.

  Tests, one program run by `corvid serve` and by the built server:
  - typed path and query parameters, JSON and HTML answers;
  - a bad parameter's 400 with the same words;
  - 404 and 405;
  - a refused route named at build.
- [x] NR-2. Request bodies on POST, PUT and PATCH: JSON and forms, decoded by the body type's plan. The wrapper already checks CSRF on unsafe methods.
- [x] NR-3. Per-request traces (`Corvid-Run`), as serve records them.
- [ ] NR-4. A route that serves a stream, as SSE: NS-6c.
- Filed, waiting on native callers: `requires` and sessions, `@approval`, actions.

## Not in scope

- A pool of long-lived runner processes.
- Uploads, `live` routes, media responses and verified webhooks, each refused by name until filed work takes it up.

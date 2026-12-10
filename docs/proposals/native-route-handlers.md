# Native route handlers

**Status:** proposed 2026-12-09 by the Mac session; NR-1 to NR-4a shipped 2026-12-09, NR-4b 2026-12-10. No grammar change. Takes up the roadmap item "No route handler runs natively", filed while scoping NS-6c (a route that serves a stream natively), which waits on it.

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
- [x] NR-4. A route that serves a stream, as SSE: NS-6c. Designed 2026-12-09 in "A route that serves a stream (NR-4)" below, in two slices:
  - [x] NR-4a. Done 2026-12-09. Items, the end and an untyped stop, with every route whose stream can stop for a typed reason refused at build by name.
  - [x] NR-4b. Done 2026-12-10. Typed stops: a budget, a token limit, a confidence floor and a timeout answer the codes `corvid serve` gives, and NR-4a's refusal is lifted.
- [x] NR-5. Done 2026-12-10. The answer before the export: a built server answers when the runner's answer is complete, not when its trace export at exit is. Designed in "A run's export after its answer (NR-5)" below.
- Filed, waiting on native callers: `requires` and sessions, `@approval`, actions. Proposed 2026-12-10 in [native callers](native-callers.md), slices NC-1 to NC-5.

## A route that serves a stream (NR-4)

```corvid
agent findings(code: String) -> Stream<Finding>:
    for line in lines(code):
        if suspicious(line):
            yield Finding(line)

server review:
    route GET "/review" query Source -> json Stream<Finding>:
        return findings(query.code)
```

`corvid serve` answers a route whose handler returns `Stream<T>` with Server-Sent Events, in the protocol both tiers read (`docs/proposals/stream-failures.md`):
- `chunk` with each item's public JSON;
- `completed` with `null` when the stream ends;
- `failed` with `{"error", "detail"}` when it stops, mapped by `corvid_driver::public_failure`.

The built server gives the same events.

- **The runner writes the events.** `corvid_route_streamed(stream, plan, ...)` reads the handler's stream with `corvid_stream_next`, the call a compiled `for` makes, and encodes each item through the item type's plan. It writes each event to standard output as an SSE frame and flushes it. It writes `completed` at the end. The event names come from one place in `corvid-runtime`, which serve's `route_stream` uses too, so the two servers cannot name them differently.
- **The wrapper passes the frames on as they come.** A stream route answers `text/event-stream` at once, and the body is the runner's standard output, read as it is written. Nothing is held whole.
- **A runner that stops without `completed`** ends the body with `failed` carrying the public failure for its exit, and the server log gets what the runner wrote to standard error. A crash, a trap or an outage no `try` caught is `handler_failed`, as serve answers an error the mapping has no code for.
- **A client that leaves stops the work.** Dropping the body kills the runner, so a model stops generating for no one, as dropping serve's stream cancels its producer.
- **Time.** The handler timeout bounds the time until the stream opens, its first frame. After that the stream runs while the client reads, as under serve, which puts no timeout on a stream.
- **`Corvid-Run`.** The runner announces its run when it selects the route, before any item. A program that records its runs is answered once the announcement arrives, so the header can name the run. The server knows from the program whether it records runs.

**Typed stops (NR-4b).** Serve answers a stream that broke its budget, its token limit, its confidence floor or a timeout with that stop's own code (`budget_exceeded` and so on). Native code stops the program from many places, with only a message. Answering those stops as `handler_failed` would be degrading. So NR-4a refuses at build, by name, a stream route whose handler can reach one of them: an `@budget`, a prompt with a token limit or a confidence floor, or a `try ... timeout` in the call tree. NR-4b gives the runtime's stop paths the kind of stop. The codes and sentences of `corvid_driver::public_failure` move to `corvid-runtime`, which the driver's mapping then calls. In a route runner, a stop writes its `failed` event before the process ends. NR-4b then lifts the refusal.

**Alternatives considered.**
- *The runner writes plain items and the wrapper frames them.* The wrapper would need to know the end and the failure apart from a crash. That is a second protocol on standard output, beside SSE, for no gain.
- *Buffer the stream and answer it whole.* That is not a stream: the first item would wait for the last, and the client could not stop the work.
- *Map exit statuses to typed stops.* Each kind would need its own exit status, and the budget's amount would still be missing from the sentence.

**Tests.** One program served by `corvid serve` and by the built server gives the same event sequences:
- a streaming agent's items and `completed`;
- a stream that fails partway (`failed`, `handler_failed`);
- an empty stream;
- a client that leaves early stops the runner;
- a refused stream route is named at build (NR-4a);
- each typed stop gives serve's code (NR-4b).

## A run's export after its answer (NR-5)

A program whose `traces:` block declares `export:` sends each run's trace to its collector when the run ends. A compiled run does this at exit (`corvid_runtime_shutdown`), and the built server waits for the runner to exit. So every answer waits on the collector, and the handler timeout counts that wait. `corvid serve` answers first and queues the export.

- **The runner says when its answer is complete.** After printing and flushing the answer, `corvid_route_answered` writes a line on standard error: `ANSWER_LINE` (`corvid-answered: `) and the answer's length in bytes.
- **The server answers then.** Once it has read that many bytes of standard output, it answers with them, as if the runner had exited 0. A runner that exits first is answered as before, by its exit status.
- **The export finishes in the background, bounded.** A reaper thread waits for the runner, logs what it writes to standard error after the answer (an export that failed, say), and stops it after `EXPORT_GRACE` (60 s). At most `EXPORTS_IN_FLIGHT` (256) runners may be exporting at once. Past that, a new answer still waits for its runner to exit, the bound serve's queue keeps, so a slow collector slows answers rather than growing the server without limit, and the server says so in its log.
- A refused request (exit 3) and a stream end as before; a stream's export already follows its last event.

**Alternatives considered.**
- *The runner re-runs itself to export in a detached process.* That is one more process per request with no bound, under exactly the load where the collector is slow.
- *The server exports the trace itself.* The OTLP mapping and the collector's credential live in the runtime, and the generated server would need a second copy.
- *Closing standard output after the answer.* It needs a platform call on each operating system, and the server would still not know the answer was a success until the exit.

## Not in scope

- A pool of long-lived runner processes.
- Uploads, `live` routes, media responses and verified webhooks, each refused by name until filed work takes it up.

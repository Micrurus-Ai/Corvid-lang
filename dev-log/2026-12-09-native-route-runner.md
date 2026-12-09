### A built server runs the program's routes (native route handlers NR-1)

**Why.** Scoping NS-6c (a route that serves a stream natively) found that `corvid build --target=server` ran none of a program's routes. The build dropped every route handler. The wrapper answered only `GET`, and for every path it ran the entry agent with no arguments and answered `{"result": ...}`. So the contract, OpenAPI and TypeScript client described routes the built binary did not have. The [proposal](../docs/proposals/native-route-handlers.md) plans NR-1 to NR-4. This entry is NR-1.

**What changed.**

- **One rule for a request field's texts (NR-1a, its own commit).** `corvid_public_json::request_text::field_texts` decides what a query or form field's texts mean for its shape: one text, absent, or many. `corvid serve`'s form and query reader moved onto it, and the route runner uses it, so the two servers cannot read a query differently.
- **The route runner.** `corvid-codegen-cl/src/route_runner.rs` lists the program's routes in declaration order, each with its handler and the shape of each path and query field. It refuses by name what native code cannot run yet. `lowering/route_main.rs` emits a `main` like the job runner's. It starts the runtime and hands it the table. It then switches on the route the runtime selected, decodes `path` and `query` through their types' plans, calls the handler as a traced run, and prints the answer.
- **Runtime exports** (`ffi_bridge/route_runner_exports.rs`):
  - `corvid_route_select` reads `CORVID_ROUTE`, `CORVID_ROUTE_PATH` and `CORVID_ROUTE_QUERY`;
  - `corvid_route_path` and `corvid_route_query` build each record's public JSON from text with `request_text_json` and decode it by its plan;
  - `corvid_route_answered` prints the result's public JSON, or a page's text.

  A value not of its type exits 3, with the `{"error", "detail"}` body on stdout, in serve's words.
- **The build.** A server build of a program with routes keeps the handlers and builds the route runner. Any route it cannot run is an `E1002` naming the route and the reason, with the hint to use `corvid serve`. `NativeBuildOutput.server_routes` carries the same list to the wrapper, so the two agree on every route's position.
- **The wrapper** (`server_render.rs`):
  - it matches the request's path against the routes and hands the runner the route, the raw segments and the raw query;
  - it answers `200` with `application/json` or `text/html`, `400` on exit 3, `404` for an unmatched path and `405` for an undeclared method;
  - it reads the runner's stdout and stderr on separate threads, so a large answer cannot block the runner on a full pipe.

  A program with no routes keeps the entry-agent answer.

**Found and strengthened.**

- `corvid serve` answered a path no route declares, and a method a route does not declare, with axum's empty-bodied `404` and `405`. A client got no reason. Serve now answers both with the public failure envelope, `{"error": "not_found" | "method_not_allowed", "detail": ...}`, the built server's words, and the parity test holds the two together.
- The built wrapper checked the method before the path, so `POST /missing` was a `405` where serve says `404`. It now matches the path first.
- Rust's stdout is never flushed by a C `main`, so the runner's answer was lost. `corvid_route_answered` and the 400 path flush explicitly.

**Design.** The alternatives are in the proposal:
- decoding in the generated wrapper would copy the public JSON mapping;
- a cdylib called per request would serialize requests behind a lock and lose crash isolation;
- an entry-agent catch-all would give two answers for one path.

The table travels as JSON that the runtime reads, with shapes serialized from `corvid-types`, so codegen and runtime share one description. Narrowed to `GET` routes. Every other kind is refused at build, never served differently. The widening is on the roadmap as NR-2 (bodies), NR-3 (traces) and NR-4 (streams).

**Three tiers.** Backend: a program's routes run as native code in production. Frontend: the contract, OpenAPI and TypeScript client now describe the built server truthfully, and a page's links reach handlers in production as in development. AI: an assistant calling a deployed app's routes gets the same typed answers from either server.

**Proof.** `crates/corvid-cli/tests/native_routes.rs`:
- one program, served by `corvid serve` and by the built server, gives the same status, content type and body for each case:
  - typed path and query parameters, a repeated `List` field and a percent-encoded value;
  - a JSON answer and an HTML page;
  - a bad path parameter's `400` and a repeated single-value query field's `400`;
  - `404`, `405`, and `POST` to an unmatched path;
- a program with a `POST` route fails to build, naming `POST /notes` and only it.

### A built server reads request bodies (native route handlers NR-2)

**Why.** NR-1 ran a program's `GET` routes in a built server and refused every other method. A real application writes too: creating an order, submitting a form. NR-2 reads JSON and form bodies, as the [proposal](../docs/proposals/native-route-handlers.md) planned.

**What changed.**

- **The route table** (`corvid-codegen-cl/src/route_runner.rs`). Each route now carries how its body is read (`RunnerBody::Json`, or `Form` with each field's shape), and `POST`, `PUT`, `PATCH` and `DELETE` routes are built. A `Bytes` body is refused by name, as is a body type with no native JSON form.
- **The runner** (`corvid_route_body`). It reads the body from standard input:
  - a form is decoded as UTF-8, split into pairs, and read field by field by the request-text rule (`field_texts`), through one `text_record` that queries now share;
  - any other body is parsed as JSON and decoded through the plan, refusing undeclared fields as serve does. A body not of its type answers serve's `invalid_body` 400: the decoder's located error with `error` and `detail`.
- **The wrapper** (`server_render.rs`):
  - it matches a request to its route by path and then method, so one path can carry several routes, and an undeclared method on a declared path is a 405;
  - a form route answers another media type with serve's 415;
  - it reads the body, up to the shared limit, and writes it to the runner's standard input on a thread of its own;
  - it waits for the runner on tokio's blocking pool rather than one of the server's own threads. Before this, each running handler held one of the server's worker threads.
- **One body limit.** `corvid_driver::request_limits::REQUEST_BODY_LIMIT_BYTES` (2 MiB) is the limit axum's `Bytes` extractor applies under `corvid serve`. The wrapper read only 4 KiB, so most real bodies would have been refused. The parity test sends both servers one byte over the limit.

**Found and strengthened.**

- **List length refinements were never checked on JSON** (its own commit). `corvid-public-json`'s decoder checked `where` refinements on `Int` and `String` fields only. A field `tags: List<String> where len_between(1, 2)` was therefore unchecked in every JSON decode: serve's route bodies, `T.from_json` and native code. The interpreter's own conversion did check it. The decoder now counts a list's items and reports the list by its length.
- **The schema never stated a list's bounds.** OpenAPI wrote a refinement's bounds only on scalar fields. A length on an array is `minItems`/`maxItems`, which is what it now writes.
- **Two wordings of one refinement.** Serve's query and form reader checked refinements through `corvid_vm::conv::check_field_refinement`, while its JSON bodies used the public-json decoder, so one refinement produced two different messages. The reader now uses `corvid_public_json::refinement_violation`, worded by a new shared `decoded_text_refused`: "form param `quantity`: `12` is not a value between(1, 10)". The route runner uses the same function.

**Design.**
- **The body travels on standard input,** not in the environment. That keeps the full body limit, and no size cap from the operating system applies.
- **The method is matched after the path,** as axum routes under serve, so `GET /orders` and `POST /orders` are two routes, and `PATCH /orders` is a 405, not a 404.
- **`DELETE` is built with the rest.** It carries no body, so it is as simple as `GET`.

**Three tiers.** Backend: a program's write routes run natively in production. Frontend: a form posted to a built server gets the same 400 and 415 answers it gets in development. AI: an assistant posting to a deployed app's routes is answered by the same typed refusals.

**Proof.** `crates/corvid-cli/tests/native_routes.rs`. The same program, served both ways, gives the same status and body for:
- a JSON body, including one sent without a content type;
- a wrong field type, a broken refinement, an undeclared field and malformed JSON;
- a form with a percent-encoded value;
- a form's wrong type, its broken refinement, a repeated single-value field, and a form route sent JSON (415);
- `DELETE`;
- a query list over its length refinement;
- `PATCH` on a path that declares `GET` and `POST`;
- a body one byte over the limit (413).

A `Bytes` body is named at build. corvid-public-json and corvid-abi have unit tests for the list refinement and its schema.

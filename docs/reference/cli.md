# CLI reference

## Overview

`corvid <command> [args]`. Every command supports `--help`. The
canonical help output lives in `corvid --help`; this page is the
overview.

A command that refuses the program it was given exits 1: a compile error, an argument its type refuses, a program with no agent to start with, or what a build cannot make yet, such as a library that carries its own Python. The program has to change. A command that could not do its work exits 2: a file it cannot read or write, or a flag it does not take. `corvid build` and `corvid run` follow this rule; other commands still exit 2 for some refusals of the program.

## Project board starter

`corvid new board` creates the project board in a new `board` directory with its source and SQLite migration, and leaves it ready to serve: it runs `corvid migrate up` and `corvid run src/main.cor --target interp` there, which make the local database and add the two starting cards. If either fails it says which and prints both to run by hand. From that directory run `corvid serve --dev-sign-in` to try it on your own computer with a local sign-in page, or configure the invited-user identity provider and run `corvid serve src/main.cor`. The editor role enables the move controls. See the [project board example](../../examples/project_board/README.md).

## Live client transport

Add `data-corvid-form-progress` to a `data-corvid-form-region` containing a generated action form, a `role="status" data-corvid-form-status` element and a `data-corvid-form-result` element. When the contract advertises progress, the browser sends its preference on the POST and follows the admitted run's same-origin event stream. Each group shows finished, succeeded, errored, cancelled, running and pending counts. Queued and waiting states keep the subscription open. Reconnect uses GET. To reopen the same run after closing the page, give the region a stable HTML `id` and add `data-corvid-form-resume`. The current page URL then includes the handle in its fragment. Opening it repeats the authorized reads. A terminal snapshot triggers a status GET and the form renders `result.status` and `result.body`. A refused read asks the person to sign in or check access. A missing run is reported as unavailable or expired. Forms without the opt-in or capability keep their existing flow. [Runnable form](../../scripts/fan_out_progress.cor) and [Served protocol](../proposals/live-fan-out-progress.md#backend-as-built-2026-12-03)

`corvid contract app` publishes each live declaration's `server`, `name`,
`path`, ordered `path_params`, `row_type`, ordered `key_fields` and policy.
Look up `row_type` in `types` for its public JSON fields. Both `route` and
`live` accept `{board: Int}` in the source path. The contract path uses
`{board}` and records its type separately. An unannotated segment is a String.

`corvid contract ts-client` generates a method per live declaration. For
`live "/boards/{board: Int}/cards" -> Card` on `board_app`, subscribe with
`const stop = api.live.board_app.cards(7, observer)`. Path arguments appear
in declaration order, followed by the observer. Its `rows` callback receives
`readonly Card[]`. Call `stop()` when the component unmounts. If a public
callable uses the name `live`, the generated group appends underscores until
its name is available.

The SDK exports `livePath(template, values)`. Pass a normalized contract path
and a record of named string or safe integer arguments. The result contains
one percent-encoded segment per placeholder. Both browser clients use this
function. The compiler's template helper
`ui.live_rows(server_name: String, subscription: String, arguments: List<String>, content: List<ui.View>) -> ui.View`
takes the positional arguments as text and wraps the child views in a live row
template. Application code uses the checked child loop.
[Live rows](grammar.md#live-rows-in-view-layouts)

The TypeScript SDK provides
`CorvidClient.subscribe<Row>(path, keyFields, observer): () => void` for client
bindings. The binding supplies the concrete encoded path and the ordered names
of the table's key fields. String keys and exactly representable safe integer
keys are supported. An inexact numeric key terminates delivery. The browser
uses its session cookie on the WebSocket connection. HTTP request headers in
the client options apply only to fetch requests.

`LiveObserver<Row>.rows(rows)` receives a complete ordered list after a
snapshot or change. Rows with the same key and revision keep their identity.
`LiveObserver<Row>.error(error)` signals terminal failure. Clear the displayed
result on error. A scoped denial yields a `CorvidError` with status 403 and
body code `forbidden`. Session invalidation ends every subscription on the
connection. Call the returned function when the owner unmounts. Multiple
calls are safe. The Corvid component binding remains pending.

## Project commands

```sh
corvid new <name>                       # scaffold a new project
corvid new <name> --web                 # scaffold a page, GET / route and rendering test
corvid build <file>                     # compile to target (default native)
corvid build <file> --target=wasm       # WASM target
corvid build <file> --target=server     # a server that runs the program's routes natively
corvid build <file> --target=jobs       # a job runner: runs the agent its durable job names
corvid build src/main.cor --target web  # package routes and browser assets in target/web.tar
corvid build <file> --target=cdylib --sign <key>   # sign the library's ABI descriptor (docs/operations/receipts-and-signing.md)
corvid build <file> --python-from <file>   # offline: the standalone Python `[python] bundle` asks for (docs/guides/ffi-python.md)
corvid build <file> --for-tests         # build for tests (see "Test switches" below)
corvid run <file>                       # build and run an agent
corvid run --for-tests <file>           # a test run: honours CORVID_APPROVE_AUTO=1
corvid serve --for-tests                # a test server: honours the test switches
corvid run <file> --show-engine         # say which engine runs it: native code or the interpreter
corvid check [file]                     # typecheck file or project src/main.cor
corvid check [file] --native            # also list what native code cannot run in it yet
corvid test <file>                      # run its test declarations; prompts answer from answers/
corvid test <file> --only refund        # run the tests with `refund` in their name
corvid test <file> --live               # ask a model for each prompt instead (costs money)
corvid test <file> --update-baseline    # record the evals' scores in .corvid-evals/ (docs/reference/evals.md)
```

### Test switches

`--for-tests` on `corvid serve`, `corvid run`, `corvid act`, `corvid build`, `corvid jobs run` and `corvid schedule run` asks for a run made for tests. Only such a run honours a test switch: `CORVID_TEST_MOCK_LLM=1` (a stand-in answers every model call), `CORVID_TEST_MOCK_TOOLS` and `CORVID_TEST_MOCK_INT_TOOLS` (the tools they name answer from a list, or return a fixed number) `CORVID_APPROVE_AUTO=1` (every approval asked at the terminal is answered yes) and `CORVID_TEST_STILL_RUNNING_EVERY_MS` (a keyed action call that still runs says so every so many milliseconds, in place of every minute).

- `corvid serve`, `corvid jobs run` and `corvid schedule run` refuse to start with a switch set unless they are given `--for-tests`. The refusal names each switch that is set and exits 1.
- `corvid run` and `corvid act` honour the model and tool stand-ins without the flag. They honour `CORVID_APPROVE_AUTO` only with `--for-tests`, and refuse to start with it set otherwise. The flag goes before the program's arguments (`corvid run --for-tests src/main.cor 42`) and before an action's own flags; `corvid act` does not take it with `--server`.
- `corvid replay` honours the stand-ins and refuses to start with `CORVID_APPROVE_AUTO` set.
- `corvid test` and `corvid eval` honour the stand-ins and do not read `CORVID_APPROVE_AUTO`.
- `corvid build --for-tests` makes a native program, a job runner, a server or a library that honours the switches and says the line as it starts; it is refused for `web` and `wasm`. What `corvid build` makes without the flag honours none: a program or server started with one set refuses to start, names it and exits 1, and a library refuses each call while one is set. A worker started with `--for-tests` builds its job runner for tests too.

A run that honours a switch says which on standard error as it starts, once: `corvid: test switches are on: CORVID_TEST_MOCK_LLM (a stand-in answers every model call). Not for production.` `corvid test` and `corvid eval` do not say it. `corvid doctor` names a switch that is set in its environment. The book's [testing chapter](../book/15-testing.md#test-switches) has the table of who honours what.

`corvid build`, `corvid run` and `corvid serve` show the warnings `corvid check` shows, in the same words, on stderr, once: a build before it says what it wrote, a run before the program starts, a serve before it listens, and each beside the errors when it stops. A warning never stops any of them. `corvid run` prints the program's own output on stdout and nothing else there, on the interpreter and in native code alike. `corvid serve` compiles the program once, when it starts, so it shows them once, before it listens.

**Which engine `corvid run` uses.** `corvid run` checks the program first. When native code can run all of it, it builds the program once and runs it as native code; otherwise it runs it on the interpreter and says why in one line on stderr that starts `↻ running via interpreter:`. `--target native` asks for native code and refuses a program native code cannot run, naming what; `--target interpreter` asks for the interpreter. `--show-engine` prints one line on stderr before the program starts, `↻ running as native code` or `↻ running via interpreter: ...`, whichever engine was chosen and whoever chose it. Without it a run as native code says nothing.

`corvid check --native` lists what that check finds, each in the words `corvid run` and `corvid build` give it, with the agent and the line: one entry for each statement native code cannot run, and one for what the entry agent's command line cannot carry. It exits 0 for a program with no errors, since a program native code cannot run yet is still a correct program. Every use of a grounded number or a grounded `Option`, and every name bound again with another type, is listed with its own line; a use written inside another one already listed is not listed again. The list is made for a plain `corvid build`: it does not say what `--target=server` or `--with-tools-lib` would change, or what this machine or `corvid.toml` adds (a missing `[python] library` line, `--mode mock`).

The check and the code generator are two parts of the compiler, and they can disagree: the check passes a program the code generator then cannot build. That is a bug in Corvid, and the program is correct. Plain `corvid run` then runs it on the interpreter, and says so in one line that names what could not be built and asks for a report: ``↻ running via interpreter: native code could not build this program: a `match` on `List<Int>` is not one native code runs yet (line 11). `corvid check --native` did not list this, which is a bug in Corvid and not in your program; please report it at https://github.com/Micrurus-Ai/Corvid-lang/issues``. Nothing of the program has run when this happens, so nothing it does happens twice. `corvid run --target native` refuses the same program with the same sentence and exits 1, and `corvid build` still stops on it.

### Built servers

`corvid build src/shop.cor --target=server` writes `target/server/shop_server`, an HTTP server, and `target/bin/shop-routes`, the program's compiled route runner (each ends in `.exe` on Windows). The route runner has a name of its own, so a plain `corvid build` of the same program, which writes `target/bin/shop`, never replaces it. The server checks at start that the route runner beside it is the one it was built with, and if another build replaced it, refuses to start and says to build the server again.

**What it needs.** This build needs Rust: it compiles a small Rust program around your handlers with cargo, and the first build downloads Rust libraries from crates.io. Without Rust it refuses before any work and gives the line that installs it. When cargo is installed but does not run, as rustup's does when no toolchain is chosen for your home folder, it says that, with what cargo said, and `rustup default stable` chooses one. A plain `corvid build`, and the built server once made, need no Rust.

**Sharing compiled libraries.** Cargo compiles those libraries inside the project, so each new project compiles them again, which is most of a first build. To compile them once, set `CORVID_SERVER_BUILD_CACHE` to a folder: every server build that names it compiles there and reuses what an earlier one compiled, and the finished server is still written to the project's `target/server/`. Two programs with the same file name are compiled apart in that folder, builds that run at once take turns, and once a server is copied out what was compiled for its program is removed, so the folder holds the libraries and does not grow with each build. A folder that cannot be written to, or that holds files that are not a server build's, is refused before anything is compiled; name a new or empty one.

**Where it listens.** The server listens on `CORVID_HOST` and `CORVID_PORT` (`127.0.0.1` and `8080` when not set) and answers `/healthz`, `/readyz` and `/metrics` itself, `/openapi.json` with the document `corvid serve` serves at that address, and `/.well-known/corvid` with the Application Contract. The server prices the contract when it starts, with the prices `corvid.toml` gives and the default model `CORVID_MODEL` names, as `corvid serve` does, so the two servers serve the same contract; a server that cannot price it does not start. It runs the program's routes as `corvid serve` does:

- each request is matched to the route that declares its path and method, and the route runner runs that route's handler as native code, one process per request;
- path and query parameters are read from request text by the same rules as `corvid serve`: an `Option` query field may be left out and a `List` field is repeated (`?tag=a&tag=b`);
- a `body` is read as public JSON and a `form` as `application/x-www-form-urlencoded`, through the body type's plan; a field the type does not declare is refused in either, and a JSON key given two values, and a form route answers another media type with `415`;
- a `json` route answers its result's public JSON with `200`, and an `html` route its text as `text/html`;
- a parameter or body that is not of its type, or breaks its `where` refinement, is `400` with `{"error", "detail"}` naming it, in `corvid serve`'s words;
- a path no route declares is `404 not_found`, and a method its routes do not declare is `405 method_not_allowed`, on both servers;
- a body over 2 MiB is `413`, the limit `corvid serve` reads too;
- a browser, which lists `text/html` in `Accept`, is answered as `corvid serve` answers it: a failure is a small page that says what the JSON says, with a way back; a page nobody is signed in for goes to sign-in; a form posted to an action goes back to its page when it ran, and a form an action refuses comes back holding what was typed, with each message beside its field. A form posted to a route that refuses its values comes back the same way, at the address it was posted to, on both servers. A caller that did not ask for a page keeps the JSON body;
- a route whose handler returns `Stream<T>` answers `text/event-stream` with a `chunk` event per item as it comes, `completed` at the end, and `failed` with `{"error", "detail"}` if it stops, as under `corvid serve`: a passed `@budget` is `budget_exceeded`, a prompt's token limit `token_limit_exceeded`, its confidence floor `confidence_below_floor`, a `try ... timeout` `handler_timeout`, and any other failure `handler_failed`; a request past its declared limit is `request_timeout`, which holds the wait for the first event and each wait after it (on a server that declares none, `CORVID_HANDLER_TIMEOUT_MS` bounds only the wait for the first event), and a client that leaves stops the work;
- a route that `requires` a signed-in caller is checked as `corvid serve` checks it: the session cookie is read from the program's durable store, a state-changing request must carry its CSRF token, the caller's roles are read fresh, and the handler's `actor` is the verified caller; no session is `401`, too little authority or a missing token `403`. A program with such routes must be started with `CORVID_SERVE_DATA_DIR` (the session store `corvid serve` keeps there) or `CORVID_SERVE_STATE=memory` (kept only while the server runs, in a directory of its own it removes at stop), or the server refuses to start and names both; the CSRF secret is `CORVID_CSRF_SECRET`, or the one kept in the data directory. It checks every setting before it listens and names each one that is missing or not valid, all at once; a value is never shown. Two settings an earlier release read, `CORVID_REQUIRE_AUTH` (which let in any bearer token) and `CORVID_RATE_LIMIT_REQUESTS` (which answered `429` to every caller after a count, until a restart), are named in that list when set, on a built server and under `corvid serve` alike, and the server does not start: who may call a route is its `requires`, and Corvid has no rate limit for requests yet ([a built server's guards do what they say](../proposals/a-built-servers-guards-do-what-they-say.md));
- a program with an `identity` block answers `/auth/{provider}/login`, `/auth/{provider}/callback`, `/auth/logout` and `/auth/session` as `corvid serve` does, sessions kept in the same store; each provider's `CORVID_OAUTH_<PROVIDER>_CLIENT_ID` and `_CLIENT_SECRET` are checked when the server starts, and a missing one stops it, naming it. With a provider's credentials set, `CORVID_PUBLIC_URL` must be set too, to an `https://` address or an `http://` address of this computer, since a provider sends people back there and no server takes that address from a request; both servers refuse to start without it, in the same words. Started with `--dev-sign-in` (`./target/server/main_server --dev-sign-in`), it serves the development sign-in page `corvid serve --dev-sign-in` serves, with the same rules: only the flag turns it on, it refuses to start unless `CORVID_HOST` is an address of this computer and `CORVID_PUBLIC_URL`, when set, names this computer, and the people it signs in are kept in `dev-sign-in.sqlite` under `CORVID_SERVE_DATA_DIR`;
- each `action` is served at `POST /actions/<name>`, as under `corvid serve`: its `requires` is checked first, then its input is read as JSON or a form by the rule the contract publishes (one parameter of a declared type is the whole input, anything else is one field per parameter), then it runs, and a `Caller` parameter is the verified caller. A refused input is `400` naming the field, in `corvid serve`'s words, and any other media type `415`;
- each call a signed-in person makes is recorded in the activity store under `CORVID_SERVE_DATA_DIR` (`activity.sqlite`, the file `corvid serve` writes), from its request to how it ended, and that person reads it at `GET /__activity` and `GET /__activity/<id>`. A call that fails, or that is stopped for running past its declared limit (or `CORVID_HANDLER_TIMEOUT_MS` for a server that declares none), is recorded as failed with the sentence its caller was given. A run stopped at a declared limit ends its own trace, failed with the same sentence. What a run spent on models (`cost_usd`) and what an assistant said about its call (`assistant_said`) are recorded as `corvid serve` records them; a run the server stops from outside (past `CORVID_HANDLER_TIMEOUT_MS`, or a stream whose caller left) is not charged yet. A call cut off when the server stops, or one whose caller left a plain action, is not recorded yet: `corvid serve` records the first `failed` and the second `cancelled`, and a built server leaves both `pending` for now. A reversible action's change is undone at `POST /__activity/<id>/undo`, as under `corvid serve`: the rows it wrote are put back in one transaction, and a newer edit is kept and answered as a conflict;
- an assistant presenting a person's grant (`Authorization: Bearer`) calls an action as under `corvid serve`: the grant must be live and name the action at `allow`, the source must offer it with `assistants: allow`, and the person's authority is read fresh; the call runs as that person and is recorded as the assistant's, with the grant's label. a person makes, lists and revokes a grant at `/__delegations` on either server, with the same answers and refusals, in the store both servers read;
- for an action, a run receipt (`Prefer: respond-async`) is given as `corvid serve` gives it, with `GET /runs/<run>`, its fan-out counts, its progress stream at `/runs/<run>/progress` read by the person who started the run, and its cancel at `POST /runs/<run>/cancel`, which stops the run at its next tool or model call and ends it `cancelled` with status `499`. An action that answers a stream gives a receipt too: its run ends with its stream, and its result keeps the items sent, as `corvid serve` keeps them. A call with an `Idempotency-Key` gets its receipt once: a retry with the same key and input is given the same receipt, marked `Idempotent-Replayed: true`, as under `corvid serve`. A grant that names the action at `confirm` is refused `403 confirmation_required`, as under `corvid serve`: its assistant asks through `/mcp`;
- an assistant reaches the offered actions at `POST /mcp` as under `corvid serve`, through the person's session or a grant: `initialize`, `ping`, a notification and `tools/list` get the same answers, and so does every refusal, an unknown method, and a tool the person may not call, which is answered as one that does not exist. A call that the `assistants:` line and any grant both mark `allow` runs at once, as under `corvid serve`: the server runs the action's own route for the person, so its `requires`, its input's refusals, an `approve` inside it (`approval_required`) and the person's history are what a page's call gets, and the answer is the same tool result. A call that waits for the person's confirmation is held, as under `corvid serve`: its input is checked, it answers `confirmation_required` with the two paths, and the person, and nobody else, decides it at `POST /__confirmations/<id>/confirm` or `/decline` with their session. A confirmed call runs through the action's route as that person, its `requires` read fresh, and continues its history entry; a call decided twice, expired, under a revoked grant, or by a person who has since lost the authority is answered as under `corvid serve`, and its entry says why it did not run;
- when the program records its runs (`traces:`), each request is a run of its own under the traces location, rooted at its route, and the answer names it in the `Corvid-Run` header, as under `corvid serve`; with `export:`, the answer is sent as soon as it is complete, and the run's trace reaches the collector after it, as under `corvid serve`;
- a prompt is answered as the project's `corvid.toml` says. For a project that says `[models] answers = "recorded"`, the build places `corvid.toml` and a copy of the project's `answers/` folder beside the route runner (`target/bin/corvid.toml`, `target/bin/answers/`), and the server answers from that copy with nothing set; it says so when it starts, naming the folder. `CORVID_RECORDED_ANSWERS_DIR` names another folder, and `CORVID_ANSWERS=live` asks the model `CORVID_MODEL` names. A project that does not say `recorded` asks that model, and with none set a prompt fails and the message names both ways. [Recorded answers](recorded-answers.md#a-built-program-or-server) says which folder is read, and when a change to it is seen.

The build refuses a program with any route it cannot run yet, naming each route and why: a stream behind `@approval`, or a body or answer with no native JSON form. `corvid serve` runs all of them.

**Live routes.** A `live` route is served as `corvid serve` serves it: a signed-in page opens the socket, subscribes, and receives the same frames as rows change.

**Uploads.** A route that takes `body Upload<Format>` is served as `corvid serve` serves it: the upload is read as it arrives by the same reader, under the route's `@upload` limit and media types, with the same refusals, and a trace records the file's name, type, size and SHA-256, never its content. A file past the route's `disk_over_mb` is held on disk as `corvid serve` holds it: in a private directory under the data directory (`uploads`), read only when the handler calls `bytes()` or `text()`, and removed when the request ends.

**Uploads that wait for approval.** An upload route behind `@approval` keeps the file while the approval waits, in a private `kept_uploads` folder in the data directory, and holds the request by the file's SHA-256, never its bytes. The reviewer sees the file's name, media type, size and SHA-256. Approving runs the handler on the same bytes, and a file that is gone or changed refuses the run. The file is deleted once the approval is decided. `corvid serve` holds such a route the same way, through the same code.

**Webhooks and raw bytes.** A `verified` webhook route is served as `corvid serve` serves it: the provider's signature is checked over the bytes that arrived before the body is read, a delivery that fails is answered `401`, and a server whose signing secret is not set refuses to start, naming it. A route that takes `body Bytes` gets the request's bytes exactly as they arrived, whatever their media type, on both servers.

**Images and sound.** A route that answers `-> image png` or `-> audio mp3` is answered as `corvid serve` answers it: the bytes are checked against the promised format and sent raw with its media type, and bytes of another format answer `500 media_response_format` in `corvid serve`'s words.

**Streamed actions.** An action that answers a `Stream<T>` is streamed as `corvid serve` streams it, as Server-Sent Events (`chunk`, `completed`, `failed`), and the person's record of the call waits for the stream to end, as under `corvid serve`.

**Actions it refuses.** It refuses an action it cannot serve yet the same way: one that answers a stream behind `@approval`, one that runs as a durable job (it can reach a `with batch` prompt), and one whose input or answer has no native JSON form.

**Retried calls.** A program that declares `retries answered for:` is served as `corvid serve` serves it: a call with an `Idempotency-Key` runs once, a retry gets the kept answer marked `Idempotent-Replayed: true`, misuse is refused in the same words, and the answers are kept in `answered_calls.sqlite` in the data directory, which `corvid serve` uses too. A keyed call to an action that answers a stream is refused before the action runs, `400 retry_key_on_a_stream`, by both servers alike: a stream is sent as it is made, and is not kept to be sent again. A built server told to keep nothing (`CORVID_SERVE_STATE=memory`) keeps them in the directory it makes for its run, which it removes when it stops, so they last as long as the server runs, as `corvid serve` keeps them in memory.

**Approvals.** A route or action behind `@approval` is served as `corvid serve` serves it: a request waits and `/__approvals` lists, reads, approves and denies it, as JSON for a program and as the reviewer's pages for a person's browser, the same answers `corvid serve` gives. See [native callers](../proposals/native-callers.md).

**With no routes.** A program with no `server` block and no action runs its entry agent once per `GET` and answers `{"result": ...}`, as before.

### The headers a server sends

`corvid serve` and a built server decide the headers below by one rule, so the same request gets the same headers from both. A test sends the same requests to both servers and compares every header.

- **`Cache-Control: private, no-store`** is on every answer the program gives to a request that carries a sign-in: a session cookie, a bearer token or an assistant's grant. It covers every page, JSON answer, refusal and redirect, so no browser or proxy keeps one person's answer. A `Cache-Control` the answer already carries stays. Whether the request carries a sign-in is read from the request alone: an answer to someone whose session has just ended is kept out of caches too. A run's receipt and status and the activity feed carry it whoever asks.
- **An asset, the page script, Corvid's look and the icon** are the same bytes for everyone. They keep their own `Cache-Control` (above, under [Web packages](#web-packages)), signed in or not.
- **`Content-Encoding`** is on an answer that was compressed because the request's `Accept-Encoding` asked for it: gzip, deflate, Brotli or Zstandard. `Vary: accept-encoding` is on every answer that is compressed when asked, whether this request asked or not, so a cache keeps the two apart. Three kinds of answer are never compressed: a signed-in person's answer (so the sizes of encrypted answers cannot give away a form's token, the attack named BREACH); a stream (`text/event-stream`); and an image, audio, video, a font or an archive. An answer smaller than 32 bytes is sent as it is. A compressed answer has no `Content-Length`.
- **`X-Corvid-Request-Id`** names the request, in the form `req-<moment>-<count>`. Every answer carries it. The server's log line for that request carries the same id: `request_id` in the `http_request` line that `corvid serve --access-log` writes, and in the `corvid.server.request` line a built server writes.
- **`Location`** on a `202` that holds a request for approval is where to read the approval, `/__approvals/<id>`, whether the answer is JSON or the "Sent for approval" page.
- **`Allow`** is on a `405`, with the JSON failure body, on an asset's path as on a route's.
- A connection stays open after an answer. The one exception is the last answer of a built server started to stop after a set number of requests, which says `Connection: close`.

What differs between the two servers, and is meant to: `Date`, and the values each server makes for itself (a request's id, an approval's or a run's id, a cookie's value).

### Job runners

`corvid build src/main.cor --target=jobs` writes `target/bin/main-jobs`: one binary that runs any agent of the program as a durable job. A worker starts it once per job with the job's queue and id:

```sh
CORVID_JOB_QUEUE=jobs.sqlite CORVID_JOB_ID=job-42 CORVID_JOB_OUTCOME=outcome.json target/bin/main-jobs
```

The runner reads the job's task and arguments from the queue and refuses a job the way the interpreter's worker does. Each refusal has the same failure kind and message:
- a payload that is not an array (`PayloadShape`);
- the wrong number of arguments (`PayloadArity`);
- an argument its parameter's type does not accept, read strictly by the [public JSON mapping](stdlib/json.md#public-json-mapping) (`PayloadType`);
- an action's body (`ActionNotRunAsAgent`);
- the plain name of agents of two or more imported modules, which the program's own file does not declare (`AgentAmbiguous`), with each name the job could use.

A job names an agent of the program's own file by its name (`nightly`), and an agent of an imported module by the module's path from the program's directory, without `.cor`, and the agent's name (`counting.nightly`, `lib/counting.nightly`, `std:ui.button`). So a module may declare an agent of the same name as one in the program's file, and each job runs the one it names. `corvid schedule run` names a schedule's agent this way. A plain name that the program's file does not declare still finds the one imported agent of that name, as jobs stored by earlier releases name it.

A task the program does not declare (a job added by hand, or stored before the program renamed or removed its agent) is recorded as `skip`, as the interpreter's executor answers it, and the worker fails that job for good: it is dead-lettered as `AgentNotDeclared`, with a reason that names the task and says to restore it and run `corvid jobs retry --job <id>`, or `corvid jobs cancel --job <id>`. `corvid jobs run` and `corvid schedule run` print a line for each job they dead-letter, as it happens, and the job is not tried again. Otherwise the runner runs the agent with every model and tool call journaled in the job's rows, prints the result's public JSON, and exits 0.

The outcome goes to the file `CORVID_JOB_OUTCOME` names, or to standard error without one, as JSON tagged by `"outcome"`:
- `success`, with `output_kind` and `output_fingerprint`, the result's fingerprint as the interpreter computes it;
- `failure`, with `failure_kind` and `failure_fingerprint`;
- `wait`, with `until_ms` and `reason`. A run waiting for a provider's batch exits 75;
- `skip`, for a task the program does not declare; the worker dead-letters the job.

A refusal exits 1. An agent that fails while it runs exits non-zero with its message on standard error and leaves no record; the worker records that as the job's failure. An agent whose parameters or result have no native JSON form is refused as `NativeUnsupported`, naming the type. A runner started outside a job stops before it runs.

To have `corvid jobs run` and `corvid schedule run` use the runner, declare it in `corvid.toml`:

```toml
[jobs]
run = "native"
```

The worker then builds the runner when it starts and runs every job that names no action in a process of its own. A job naming an action still runs through the action path on the interpreter. A program native code cannot compile is refused when the worker starts, naming why. Leaving the setting out, or writing `run = "interpreter"`, runs jobs on the interpreter. Both tiers give a job the same outcome. A job whose process ends without a record, a crash or an agent's failure, fails as `AgentNative` with the end of what it wrote to standard error, and the worker goes on to the next job. A job's process lives no longer than its worker: when the worker is killed, or its terminal closed, the process stops with everything it started, so the job is not done twice once another worker takes it. On Windows a process the job started goes on.

`corvid schedule run` builds its worker the same way, so scheduled jobs follow the setting too.

Not yet: `corvid serve`'s durable runs, which are action runs, still run on the interpreter. A program that calls its own Rust tools chooses `native` with the same `--with-tools-cdylib` its interpreted jobs take (below). Each job's process loads that library and finds a tool's `__corvid_tool_<name>` there when it is first called. Without the flag, a native worker for such a program refuses to start, naming the tools. A job runner never links tools, so `corvid build --target=jobs --with-tools-lib` is refused ([worker tools](../proposals/worker-tools.md)). See [native durable jobs](../proposals/native-durable-jobs.md).

### Web packages

Extract `target/web.tar` and run `corvid serve src/main.cor` in the extracted directory. The archive contains server sources for the Corvid process. The browser receives the rendered page and its public assets. The build orders component source paths before compiling their handlers and sorts the archive entries.

The server adds subresource integrity to the standard interactive page footer. Unversioned compiled assets use ETags and require revalidation. A matching SHA-256 version query permits immutable caching. A stale version receives HTTP 404 with `Cache-Control: no-store`. The split quantity module pins its lazy runtime import to that runtime's digest.

The event JavaScript includes inline version 3 source maps for generated export wrappers and for direct calculations in the quantity module. Generated component handlers map to the component's source file. Mappings refer to project-relative source files and omit source contents. Browser compilation of `src/events.cor` checks its resolved import graph for Python and the server modules `std:db`, `std:env`, `std:io` and `std:secrets`. A rejected web build preserves the previous archive.

## Diagnostics & audit

```sh
corvid doctor                           # environment health check
corvid audit <file>                     # static report: approvals, replay, budgets, secrets
corvid graph [file] [--agent NAME]      # each entry point's steps, approvals and worst-case cost, and what nothing reaches
corvid graph --format mermaid|json      # the same graph as a flowchart, or the typed document (docs/reference/agent-graph.md)
corvid contract list                    # registry of compile-time guarantees
corvid contract list --json
corvid claim --explain <id>             # human-readable rationale for a guarantee
```

## Tour & examples

```sh
corvid tour --list                      # every shipped invention demo
corvid tour --topic <name>              # run a specific demo
```

## Replay & traces

```sh
corvid trace list                       # all recorded traces
corvid trace dag <trace-id>             # provenance DAG for one trace
corvid replay <trace-id>                # deterministic re-execution
corvid receipt verify <envelope> --key <public-key>   # verify a receipt signed by `corvid trace-diff --sign`
```

## Eval & model upgrade

```sh
corvid eval <file>                      # rerun against a saved trace set
corvid eval --swap-model <m> --source <file> <trace-dir>
corvid bench compare python|js         # published-archive comparison
```

## Jobs

```sh
corvid jobs run --source app.cor --workers=4    # --source is required
corvid jobs run --source app.cor --with-tools-cdylib target/release/libtools.dylib
corvid jobs schedule list
corvid jobs inspect --job <id>
corvid jobs explain --job <id>                # AI-assisted root-cause from typed trace
corvid jobs dlq                         # inspect terminally failed jobs
corvid jobs retry --job <id>
corvid jobs cancel --job <id>
corvid jobs export-trace --job <id>
corvid jobs pause --reason "<why>"      # stop leasing new work
corvid jobs drain --reason "<why>"      # pause and release active leases back to pending
```

## Auth

```sh
corvid auth actors                       # who has signed in, with their roles
corvid auth grant reviewer --to <actor>  # give an actor a role the program declares
corvid auth revoke reviewer --from <actor>
corvid auth invite <email> --role reviewer --expires-in 7d   # for `first_login: invited`
corvid auth keys issue --key-id <id> --service-actor <actor> --tenant <t> --key-file <path>   # API keys for service actors
corvid auth keys revoke --key-id <id>
corvid auth keys rotate --key-id <id> --service-actor <actor> --tenant <t> --new-key-id <id> --key-file <path>
corvid auth migrate
corvid approvals queue --tenant <t> [--status pending]
corvid approvals inspect <id> --tenant <t>
corvid approvals approve|deny <id> --tenant <t> --actor <actor> --role <role> [--reason "<why>"]
corvid approvals expire <id> --tenant <t> --actor <actor>
corvid approvals comment <id> --tenant <t> --actor <actor> --comment "<text>"
corvid approvals delegate <id> --tenant <t> --actor <actor> --role <role> --to <actor>
corvid approvals batch --tenant <t> --actor <actor> --role <role> --id <id> --id <id>
corvid approvals export --tenant <t> [--since-ms <ms>] [--out <file>]
corvid approvals explain <id> --tenant <t>
```

Every `corvid auth` and `corvid approvals` command acts on the stores `corvid serve` keeps in its data directory (`auth.sqlite`, `approvals.sqlite`): named by `CORVID_SERVE_DATA_DIR`, or by `--data-dir` for `actors`, `grant` and `revoke`. `--auth-state` or `--approvals-state` names another file instead. With none of these, the command refuses rather than opening a file serve never reads. `corvid auth invite` is for a program with `first_login: invited`: the person's first sign-in with that email redeems it and starts them with the role. The lifetime is stated (`--expires-in 7d`, `12h` or `never`), the role must be declared, and the tenant follows the program's provisioning (fixed, or `--tenant` for `tenant: from_invitation`); an open-signup program, or a claim-mapped tenant, is refused by name. A grant names a role the program's `identity` block declares (the program defaults to `src/main.cor`) and an actor that has signed in, and refuses either by name otherwise. Every grant and revoke is recorded in the auth audit log (`role.granted`, `role.revoked`), and a revoke ends the actor's sessions so the change applies at once. [Operator role grants](../proposals/operator-role-grants.md)

## Connectors

```sh
corvid connectors list
corvid connectors check                 # validate the shipped connector manifests
corvid connectors run --connector <name> --operation <op> --scope <scope> --mode mock
corvid connectors oauth init <provider> --client-id <id>   # start an OAuth2 sign-in
corvid connectors oauth rotate <provider> --token-id <id> --out <file>   # refresh a token pair into a file only you can read
```

## Migrations

```sh
corvid migrate plan                     # write the migration the program's tables need
corvid migrate status [--details]
corvid migrate up [--dry-run] [--details]
corvid migrate down [--dry-run] [--details]
```

`status`, `up` and `down` begin with one sentence saying what they found or did, such as `applied 1 migration to desk.sqlite: 001_create_ticket.sql` or `rolled back 001_create_ticket.sql on desk.sqlite`. When the files and the database history disagree, each disagreement follows on a `drift:` line and the command exits `1`. With a SQLite program, a [declaration missing from the migrations](tables.md#migrations) also gives exit `1` and the reason. Any migrations `up` just applied stay applied. `--details` adds `name: value` fields for a script or a closer look: the counts, and each migration with its checksum, describing the database as the command left it; after `down`, also the migration it rolled back and its rollback SQL file.

A Postgres program plans with `corvid migrate plan --in-its-own-schema`, in its own database inside a schema the plan removes, or with `--scratch ENV_VAR` against an empty database; see [Planning on Postgres](tables.md#planning-on-postgres).

Inside a project these need no arguments. `plan` reads the project's `src/main.cor`, and `status`, `up` and `down` run against the database that program declares in its `database` block. Elsewhere, give `plan` the source file and the others `--program <file>`. `--database <sqlite file>` names a file directly. With none of these and no declared database, they use `target/corvid.sqlite`, where a program with no `database` block keeps its stores, and print that name.

## Data keys

```sh
corvid keys new
```

Prints a new 32-byte data key in base64 for a database's
`encryption: key(secret("NAME"))`, and nothing else on stdout, so it can
be piped straight into a secret store. To rotate, see
[Sealed columns](tables.md#sealed-columns).

```sh
corvid migrate rekey <program> [--dry-run] [--batch 500]
```

After a rotation declares `previous:`, seals every row still under the
previous key again under the current one and reports how many, table by
table. `--dry-run` only counts them.

## Actions

`corvid serve` answers `POST /actions/<name>` for every `action`, and a program that declares actions and no `server` block is served too. The action's `requires` is checked first: no valid session is `401`, too little authority or a cookie session without its `X-CSRF-Token` is `403`, and the input is not read for either.

**The input.** The input comes next, as `application/json` or `application/x-www-form-urlencoded`. An action that takes one parameter of a declared type takes that value as its whole input, so a form posts the record's fields. Any other action takes an object with one field per parameter, and a form posts one field per parameter, read as a query field is: a text type once, an `Option` of one left out when absent, and a `List` of one by repeating the name. A parameter a form field cannot carry, such as a record beside other parameters, answers a form with `415` naming it; send that action JSON.

**A form.** A form cannot set `X-CSRF-Token`, so a form without that header may carry the token in its `corvid_csrf` field instead, checked by the same double-submit rule; `form_for(action, ...)` and `button_for` render the field, and it is never part of the input. Neither is `corvid_form`, the field a form says which `form_for` call drew it in; both names are reserved, so no input may use them. A form that asks for `text/html` gets a page: `303 See Other` to the page in its `Referer` when that page has the server's own origin (otherwise `/`), or, for a refusal or failure, a page naming it with the same status and a link back. A queued approval answers a page with the approval id.

**A refused input.** An input its types refuse is `400` naming the field or parameter, and the body does not run. A value that breaks a `where` rule is refused the same way, whether the rule is on a field of the record the action takes or on the action's own parameter (`action tip(copies: Int where between(1, 9), note: String)`): the `refused` list names it with the rule and its sentence ([field rules](field-rules.md#where-a-rule-is-checked)). The result is the action's return value as public JSON, with the same `202` approval and failure answers as a route.

**A stream.** An action that returns `Stream<T>` is answered as a route that returns one is, item by item. The signed-in person's record of the call at `GET /__activity` stays `pending` while the stream is sent, and is written once it ends: `succeeded` with `items_sent`, the number of items sent; `failed` with the `failed` event's sentence and `items_sent`; or `cancelled` with `"the caller left before the stream ended"` and `items_sent` when the caller goes away first.

**When the caller leaves, or the server stops.** A plain action whose caller closes the connection before it answers is stopped at its next step, and its record says `cancelled` with `"the caller left before this call answered"`; what it did before is kept. A call that must finish whether or not its caller stays is made as a run, with `Prefer: respond-async` ([action runs](action-runs.md)). A call still running when the server stops, past its drain deadline or because its process was killed, is recorded `failed` with `"the server stopped before this call answered"`: at the deadline, or when a server next starts on that data directory ([when a call never answers](action-runs.md#when-a-call-never-answers)). A built server records them in the same words.

**A returned error.** A call whose action returns one of the error cases it declares (`return Err(NotFound(card))`) is recorded `returned`, with that case as its `error`, apart from a call that did not answer (a fault, a limit, a stop), which is `failed` with the sentence its caller was given as `error.public`; both servers record it so. A record written by an earlier release keeps `failed` for a returned error. When tracing is on, each call records an `action` event with the action, the surface (`http`) and the actor. `/openapi.json` lists each action with its input schema and session scopes, and `/.well-known/corvid` lists it under `actions`.

**Who is calling.** An action reads its caller through a parameter of type `Caller`: `action claim(card: Int, by: Caller) -> Card requires authenticated:` gives `by.id`, `by.tenant`, `by.display_name`, `by.roles` and `by.permissions`. Serve fills it from the verified session, so it is never part of the input, and a sent `by` field is refused as undeclared. Corvid code passes one along, as in `claim(path.card, actor)` from a route that requires a sign-in, and the interpreter checks the action's `requires` against it: a caller without the authority is `403 insufficient_authority`, so a route that requires less cannot reach an action that requires more. An action with a `Caller` parameter must require a sign-in. A `Caller` cannot appear in an action's other inputs, a route's path, query or body, or a prompt's result, since the sender could name any caller. A built server fills it as `corvid serve` does. A program built to run on its own refuses one on the agent it starts with, since a command line has no signed-in caller. A job runner (`--target=jobs`) instead leaves out the agents that take one, and those reaching one, and runs the rest.

**An approval.** An action whose body can reach an `approve` declares `@approval(role: "...", risk: "...", data: "...", expires_ms: N, max_cost_usd: $N, irreversible: true|false)` above it, as a route does, and must require a sign-in; serve then answers `202` with an approval id, and a reviewer's `POST /__approvals/<id>/approve` runs the action and returns its result. The contract lists the policy under the action's `approval`. An action takes an agent's annotations too, such as `@budget($0.10)`, in any order with `@approval`.

**The TypeScript client.** The TypeScript client from `corvid contract ts-client` has one method per action, `api.move_card(move)` or `api.rename(card, title)`, typed by the contract; an action with `@approval` returns `Promise<T | ApprovalPending>`, whose `approvalId` and `poll` name the pending approval, and an action returning `Stream<T>` returns a `RouteStream<T>`. Every state-changing call copies the `corvid_csrf` cookie into `X-CSRF-Token`. Public agents and prompts get no client method, since no server answers a call to one; declare an `action` for what a page or a client should call. The dev console (`corvid dev`) and the React scaffold list the same actions. [Shared actions](../proposals/shared-actions.md)

A browser is shown any route's failure as a page. When a request lists `text/html` in `Accept`, as a browser does when a person follows a link or submits a form, a `4xx` or `5xx` answer with the `{"error", "detail"}` body becomes a small page with the same status, the same words and a link back to the page in `Referer` (or `/`). A script's `fetch` and command-line clients send `*/*` and get the JSON.

## Seeing what an action change breaks

A Corvid caller of a changed action fails to compile at the call. For the callers the compiler cannot see, save the contract with a release (`corvid contract app --out base.json`) and compare later with `corvid contract app --diff base.json`. Each action change is reported as `breaking`, `additive` or `note`, with every surface it reaches: `POST /actions/<name>`, the TypeScript client method, `corvid act`, and the assistant tool when the action is offered to assistants.

**When it was made.** A contract's `generated_at` is when it was made from the source, in UTC to the second: the time the command ran, under `corvid serve` the time the server started, and on a server `corvid build --target server` made the time of the build, the same in every answer. When `SOURCE_DATE_EPOCH` is set it is that time instead, so `SOURCE_DATE_EPOCH=$(git log -1 --format=%ct) corvid contract app --out base.json` writes the same bytes each time from the same source; a value that is not a whole number of seconds is refused.

**Breaking and additive.** Breaking: a removed action, a removed or renamed input field or parameter, a new required one, a changed input or result type, changed refinement bounds, a new signed-in requirement, role or permission, a new `@approval` (callers can get `202`), and a removed `assistants:` line. Additive: a new action, a new optional input, a dropped requirement. The command exits 1 when any change is breaking, so a CI step can stop the release. It also looks inside every record and choice the input and the result reach, and judges each change by direction: in the input, a new required field or a removed variant breaks a sender while a new variant does not; in the result, a new variant breaks a reader that handles every case while a new field does not.

## Calling an action from the command line

`corvid act move_card --card 3 --to Done --position 7` calls the action in `src/main.cor` (or `--file path`). Flags are read as form fields are: one per field of the record an action takes, otherwise one per parameter; a `List` repeats its flag (`--labels urgent --labels blocked`), an `Option` may be left out, and a flag the input does not have is refused. A flag is the field's or parameter's name as the source writes it, so `days_between` is `--days_between`; `--days-between`, or a flag one or two letters off, is refused with "did you mean `--days_between`?".

**The whole input as JSON.** `--json '{"card": 3, ...}'` gives the whole input as JSON instead; put `--json`, `--file` and `--mode` before the action's name, since everything after it is read as input.

**The result, and a refused input.** The result prints as public JSON, the form an HTTP caller receives; a `Stream<T>` prints one JSON value per line. A refused input prints one line for each refused value and the action does not run. Each line names the flag and says what to write, in the sentence the server gives that refusal as its `message` (``error: `--copies`: Write a number between 1 and 9.``, ``error: `--note`: Fill this in.``); a rule of your own says the words after its `else` (``error: `--date`: Write the date as 2027-03-13.``). With `--json`, a line names the value by its path in what was sent (``error: `lines[0].quantity`: Write a whole number.``).

**A returned error.** An action that returns its declared error ran and did not do the work asked, so the command exits 1: the error is printed as public JSON on standard output, and in words on standard error. A field the program refused with `Type.field.check` is told as a refused flag is.

**As yourself, on a running server.** Run here, the command line has no signed-in person, so an action that requires one is refused by name. To call it as yourself, call it on the running server with a grant you made (see Assistants below): `corvid act --server https://app.example --token-file grant.txt move_card --card 3 --to Done` (like `--file`, both come before the action's name). The input is checked here by the same rules first, then sent to `POST /actions/<name>` with the grant's token, and the server allows the call only where the grant names the action at `allow`, the source offers it and you may call it now, exactly as for an assistant using the grant; any other answer prints its status and error.

**A durable action.** An action the contract marks `durable` (one that can reach a `with batch` prompt) is started as a run instead: the command prints the run's id and where to read it, shows each change of its state and fan-out counts on stderr while it works or waits, and prints its result when it ends, exiting 1 unless it `succeeded`: a run that `returned` its declared error is not a failure, but the action did not do the work asked, so a script does not go on as if it had. The run keeps going on the server if the command stops.

**A dropped connection.** When the server answers the action's retried calls once (the contract lists a `retry_key` for it), the command names its call with an `Idempotency-Key` and sends it again after a dropped connection, so it never runs twice; otherwise, as for an action that answers a stream, it sends a call once.

**The token.** The token goes only over `https`, or over `http` to this machine, and a token file other users can read is refused: on Unix one with any group or other permission (`chmod 600`), on Windows one whose access list lets anyone but you, `SYSTEM` or Administrators read it (`icacls grant.txt /inheritance:r /grant:r %USERNAME%:F`). Each local call is traced as an `action` event with `surface: "cli"`; a call through `--server` is traced by the server as a grant's call.

`corvid run`'s positional arguments to the entry agent are read by the same rule, so any type a path segment or a query field takes works there too: `Decimal`, `Duration`, `Instant`, a plain choice, and the rest. The interpreter, native code and a program `corvid build` makes read them alike and refuse them in the same words, exiting 1: a wrong count names each parameter (``error: agent `main` takes 2 arguments, `name`, `copies`, and 1 was given``), and a refused argument names its parameter and says what to write, in the sentence the server gives that refusal (``error: argument `copies` of agent `main` cannot be `three`: Write a whole number.``). A `Bool` is `true` or `false`.

## Running an action as a background job

`corvid jobs run` and `corvid schedule run` load a program's host tools as `corvid serve` does. A project's `tools.py` is loaded without a flag. A Rust `#[tool]` crate built as a cdylib is loaded with `--with-tools-cdylib <library>`: each tool the program declares is registered from its `__corvid_tool_<name>` symbol. The worker names at start any declared tool the library lacks. A job that calls a tool nothing implements fails naming the tool and the flag, never silently.

A job has no person waiting on it, so `ask` and `choose` in a job never read the worker's terminal: the job stops with "nobody can answer `ask("How many seats?", Int)`: a job has no person waiting on it. Give the job the answer as its input when it is enqueued". Under `corvid serve`, a request's caller is not at the server's terminal either. So an action, a route or a scheduled job that can reach `ask` or `choose`, through any agent it calls, is refused before it runs: `corvid check`, `corvid serve` and `corvid build` each stop with `E0747`, naming the calls that lead to the question, as in "action `sort_ticket` asks a person at the terminal (`sort_ticket` → `pick_team` → `ask`), and no one can answer". Take the answer as the action's input instead. An agent queued by name with `corvid jobs enqueue` is known to be a job only when it is queued, so its question is refused when it is reached, as above. Should a served request still reach one, it answers `500` with `{"error": "no_person_to_ask"}`, and the server log carries the question.

`corvid jobs enqueue --task <action> --payload '<json>' --source app.cor` queues a declared action, and the workers of `corvid jobs run --source app.cor` run it. The payload is the action's input as the HTTP endpoint takes it, public JSON (`{"card": 7, "label": "urgent"}` for an action taking a `Label` record). With `--source`, it is checked against the action's input before the job is stored, and a bad one is refused with the field it got wrong. A worker checks it again before running it, so a job queued without `--source` fails with `ActionInput` instead of running on a bad input. The call is traced as `surface: "worker"`, with the job's id.

A worker runs as no one, so an action that requires a signed-in caller is refused (`ActionNeedsSignedInCaller`). Work done as a person runs on the server: `corvid act --server <url> --token-file <file> <action> ...` starts it there as a run with your grant, checked against your authority at every step, durably when the action is durable. A job whose task names an action's body rather than the action is refused (`ActionNotRunAsAgent`), so a payload can never supply the `Caller` an action's `requires` is checked against.

## Assistants

A server-backed screen can expose selected state through an ordinary read action. In the review desk, `read_review_desk(by: Caller) -> Option<ReviewState>` takes no assistant-supplied arguments. Its result contains the current caller's document title and review status, or JSON `null` for an empty desk. Each `tools/call` reads current storage under current authority. The person's private note is outside the return type. [Review desk walkthrough](../book/19-browser-views.md#let-an-assistant-read-part-of-a-screen)

An action whose first line is `assistants: confirm "Add a label to a card."` is offered to assistants at `POST /mcp`, the Model Context Protocol over HTTP (`initialize`, `ping`, `tools/list`, `tools/call`). The program needs an `identity` block, because an assistant acts only inside its person's signed-in session: `/mcp` authenticates as an action call does, with the session cookie and `X-CSRF-Token`, and answers `401` without one.

**Listing and calling.** `tools/list` lists, with each description and input schema, the offered actions whose `requires` the person meets. Any other name, including an action without the line, is answered as an unknown tool. `tools/call` checks the input through the action's types (a refused input is a tool error naming the field) and does not run the action: it answers `confirmation_required` with `confirm` and `decline` paths.

**Confirming.** The same person confirms with `POST /__confirmations/<id>/confirm` (anyone else gets `403`); the action then runs with that person as its `Caller` and answers as `POST /actions/<name>` does. `decline` drops it. A confirmation runs once and waits 15 minutes; pending confirmations are kept in the activity store and survive a restart. Each call is traced as an `action` event with `surface: "assistant"`, and each confirmation as `assistant.confirmation` (`proposed`, `confirmed`, `declined`, `expired`).

**`allow`.** An action whose line says `assistants: allow "..."` runs at once instead: inside the person's own session the assistant's `tools/call` checks the action's `requires` fresh and runs it as that person, answering `structuredContent: {"status": "done", "result": ...}` (or `approval_required` when an `approve` inside it queued one, since allowing an assistant to start an action never skips its approval).

**Grants.** An assistant outside the person's browser acts through a grant. The identity block declares `delegation: up_to 8 hours` (from `1 minute` to `720 hours`; without the line no grant can be issued and the grant routes are not served). The person then makes one with `POST /__delegations` (session and CSRF) and `{"label": "Desk assistant", "actions": [{"action": "pin_card", "mode": "allow"}, {"action": "tag_card", "mode": "confirm"}], "expires_in_secs": 3600}`, which answers `201` with the grant's `id` and a bearer `token` shown once and stored only as a hash. A lifetime beyond the cap, an action not offered to assistants, `allow` for an action the source offers with `confirm` only, and an action the person may not call themselves are each refused by name. `GET /__delegations` lists the person's grants (`live`, `expired` or `revoked`, never the token), and `DELETE /__delegations/<id>` revokes one, after which its token answers `401` everywhere.

**Calling with a grant.** With `Authorization: Bearer <token>`, `/mcp` and `POST /actions/<name>` act as the person, without a cookie or CSRF. Each call is allowed only where the grant names the action, the source offers it, and the person may call it at that moment (their roles are read fresh, so a removed role removes it from every grant). Without confirmation it runs only when both the grant and the `assistants:` line say `allow`; otherwise `/mcp` asks the person to confirm and `/actions/<name>` answers `403 confirmation_required`. Each such call is traced as an `action` event with `surface: "assistant"` and the grant's `delegation` id and `label`, and each grant as a `delegation` event (`created`, `revoked`).

**What the assistant says, and the cost.** An assistant may say why it calls an action in the call's `params._meta.reason`, never in `arguments`, which are the action's input. The person's record of the call keeps it as `assistant_said`: at most 500 characters, cut with `…`, control and text-direction characters made spaces. It is in the trace as `assistant_said` on the `action` or `proposed` event, and the activity panel shows it as "The assistant said", in quotes. Nothing checks or decides by it. Every ended run's record also says what it spent on models: `cost_usd`, exact, and `unknown_cost_calls` when some call's cost is not known; the panel shows "Cost: $0.0042" or "Cost: No cost". [An assistant's reason is shown](../proposals/an-assistants-reason-is-shown.md) [Assistant authority](../proposals/assistant-authority.md) [Assistant endpoint design](../proposals/shared-actions.md#b10-3b-design-the-assistant-endpoint)

## Live subscriptions

`corvid serve` reserves GET `/.well-known/corvid/live` for the WebSocket subprotocol `corvid.live.v1`. The Origin must match the configured public origin, or the listener's HTTP origin when serving directly. A cross-origin upgrade gets HTTP 403. A missing or unsupported subprotocol gets HTTP 400. A valid handshake to a running app without a live provider gets HTTP 503. The upgrade needs a valid session cookie from the declared identity. Serve checks the session store before it queues a delivery and checks idle sockets at expiry or within one second of an authority change. A surviving session reopens its subscriptions with fresh GET authorization. The subscription path selects a compiled live declaration, including its own permission and path argument types, even when a GET route uses the same path. When a row leaves a query, a removal frame carries its last visible contents and the committed revision of the write. Serve sends a replacement snapshot when that revision is unavailable or the snapshot takes fewer changes.

Once connected, a page subscribes with `{"type":"subscribe","id":"cards","path":"/boards/7/cards"}` and unsubscribes with `{"type":"unsubscribe","id":"cards"}`. Each open starts with an ordered snapshot. A denied id gets a `forbidden` error. Reusing an open id or sending a malformed message closes the socket with 1002. An invalidated session closes it with 1008 and server shutdown uses 1000. After 30 idle seconds the transport sends Ping and allows 30 seconds for its matching Pong. [Frame formats and reconnect semantics](../proposals/real-time.md#frontend-agreement-and-wire-protocol)

SQLite delivers commits within one serve process. For Postgres, each serve process listens for commits from its database and schema. Processes sharing login state must use the same durable auth store. Run the transport check with `python scripts/verify_live_subscriptions.py --cli <corvid>`. Add `--channel msedge` to exercise both SQLite and two Postgres processes in Edge. Use `--postgres` for the two-process wire check alone. The check starts a disposable loopback cluster with the local PostgreSQL tools or uses empty disposable databases supplied in `CORVID_TEST_POSTGRES_URL` and `CORVID_TEST_POSTGRES_SCRATCH_URL`.

The Rust host interface starts with `SessionAuthRuntime::observe_session_cookie`, which verifies the cookie and captures its authority revision using the supplied epoch-millisecond clock. Inside Tokio, `watch_session_cookie` performs the same validation and returns both the observation and a receiver for local session changes. Serve waits on that receiver while idle and checks the durable revision for writes from other processes. On the returned `SessionObservation`, `remaining_ms` gives the time until expiry and `is_current` checks expiry and committed authority changes. `while_current` runs a synchronous enqueue while it holds a SQLite writer reservation. A stale observation returns `None`. The callback must finish before awaiting I/O or accessing the auth store again.

## Web package assets

For a web project with entry point `src/main.cor`, `corvid build src/main.cor --target web` includes the files from the project root's optional `assets/` directory in `target/web.tar`. Running `corvid serve src/main.cor` in the project or extracted archive serves each at `/assets/<filename>` with its media type. These files are public. A declared GET route at the same URL causes a startup error.

Use regular files directly inside `assets/` with lowercase extensions `.png`, `.jpg`, `.jpeg`, `.webp`, `.ttf`, `.woff`, `.woff2`, or `.txt` (for accompanying licenses). Names may contain ASCII letters, digits, hyphens, underscores and dots and must start with a character other than a dot. Linked directories, linked files and subdirectories are rejected.

## Package management

```sh
corvid package metadata <file> --name <n> --version <v>
corvid package publish <file> --name <@scope/name> --version <v> --out <registry-dir> --url-base <url> --key-file <path>
corvid import-summary <file>
```

## Self-management

```sh
corvid --version
```

To update, run the installer again; to remove Corvid, run it with `--uninstall` (`install/install.sh`) or `-Uninstall` (`install/install.ps1`).

# Live routes in a built server

**Status:** proposal, 2026-12-19. No grammar change: the `live` declaration, its wire protocol and the client script stay as they are.
**Owner:** Mac (built server). Issue [#957](https://github.com/Micrurus-Ai/Corvid-lang/issues/957).
**Roadmap:** [backend and AI roadmap](../backend-ai-roadmap.md), the open built-server items; [real-time](real-time.md) and [live at scale](live-at-scale.md) define what `corvid serve` does.

## The problem

`corvid build --target=server` refuses any program that declares a `live` route, by name: "a `live` route runs under `corvid serve` only for now" (`corvid-codegen-cl/src/route_runner.rs`, `runner_route`). So a page that stays current while other people change the data can be deployed only with `corvid serve`. A board, a queue or a shared list is one of the first things a team builds, so this keeps whole applications off native code.

## How `corvid serve` does it

- **The socket.** A browser opens a WebSocket at `/.well-known/corvid/live`. The origin must be the server's own, and the browser offers `corvid.live.v2` (subscriptions and action calls) or `corvid.live.v1` (subscriptions only).
- **The session.** The socket is served only to a program that declares an `identity` block (otherwise 503), and only with a valid session cookie (otherwise 401), even when every `live` route is open. The session is watched for as long as the socket is open (`serve_cmd/live/authority.rs`): it is checked against the durable session store at least once a second, and on any change every subscription is authorized again. An ended session closes the socket with 1008.
- **Subscribing.** A subscription names a path. The path resolves to a `live` declaration, and the declaration's `requires` is checked as an HTTP GET's would be. The first answer is the query's rows, as a `snapshot` frame.
- **A commit.** When a table the query reads is committed, the query runs again, re-reading only the written rows when the commit names them. The difference goes out as `change` frames (`live_changes`).
- **Sharing.** Subscriptions with the same declaration and path share one evaluation, and so do callers with the same actor when the query reads `actor` (`serve_cmd/live/shared.rs`).
- **Authority.** A session whose authority changes has its subscriptions reopened. A session that is revoked is closed with 1008.
- **Where commits come from.** Commits made in the serving process arrive on an in-process channel. Commits made by other processes arrive only on Postgres, through `LISTEN corvid_commits` (`tables/shared_commits.rs`). On SQLite, `corvid serve` sees only its own commits.

## What a built server lacks

A built server is a small generated Rust program (`build/server_render.rs`). It holds connections and starts a route runner, the compiled program, once per request. The generated program is compiled with cargo from crates.io crates alone, so it cannot call Corvid's crates. Everything Corvid-specific runs in the runner, and the generated server only moves bytes. Three things are missing:

1. A runner is its own process and ends after one request, so the server never hears about its commits.
2. Nothing in the server holds a subscription, runs a query again on a commit, or diffs the result.
3. The server has no WebSocket support (axum without `ws`), and it does not serve the live client script (`live_assets::for_contract`, used only by `corvid serve`).

## The design

The rule the built server already follows still holds: **Corvid's logic runs in the runner, once, in the runtime; the generated server carries connections.** No line of the live logic is copied into the template.

### A program, unchanged

```corvid
table Card:
    key card: Int
    board: Int
    title: String where len_between(1, 120)

traces: none

server board_app:
    live "/boards/{board: Int}/cards" -> Card:
        return Card.where(fn (c) -> c.board == path.board).order_by(fn (c) -> c.card)

    route GET "/boards/{board: Int}" -> html String:
        return board_page(path.board)
```

`corvid build --target=server` builds it. The built server answers the page and the socket, and sends the same frames `corvid serve` sends.

### 1. A runner reports its commits

When a runner commits a write, it writes one line on its error stream, beside the lines it already writes (`corvid-run:`, `corvid-activity:`):

```text
corvid-committed: {"database":"main","tables":["card"],"rows":{"card":["7"]}}
```

The line holds the same `TableCommit` the runtime announces in-process, and the runtime writes it from the same place (`Runtime::announce_commit`). Like the existing lines, the line's name is a constant in `corvid_runtime::ffi_bridge` that the template inlines.

On Postgres, the server also needs commits from other processes, as `corvid serve` hears them. The generated server cannot speak Postgres, so it starts one long-lived runner in a listening mode (`CORVID_LIVE_LISTEN=1`). That runner runs `share_table_commits`, the same code `corvid serve` uses, and writes each commit it hears as a `corvid-committed:` line. On Postgres, a runner's own writes already reach that listener through `pg_notify`, so a runner does not also write the line, and no commit arrives twice. Which database does what is decided in the runtime, not in the template.

### 2. The runner runs the query and the diff

A subscription's evaluation runs in a runner started in a live mode:

- `CORVID_LIVE` names the declaration and the path.
- The caller's credentials arrive as they do for a route.
- On standard input come the rows the server last sent, and the commit's written rows when it named them.

The runner resolves the path, checks the declaration's `requires` with the route policy it already uses for routes, and runs the query, re-reading only the written rows where `corvid serve` would. It computes the frames with `live_changes` and writes them and the new rows as JSON. It refuses as a route does: 401, 403, or a typed failure.

The server keeps, for each shared evaluation, the last rows and the subscribers. It sends the frames it is given. Sharing follows the same key as `corvid serve`. The key is computed by the runtime and returned with the first answer, because only the runtime knows from the IR whether the query reads `actor`.

### The session, watched by the runtime

The socket needs a signed-in session even for an open route, so slice 1 carries it too. The listening runner of part 1 starts for every program with a `live` route, on any engine. Besides commits, it watches sessions. When a socket opens, the server writes the session cookie to that runner's standard input, under the socket's number. The runner validates it with `watch_session_cookie`, the call `corvid serve` makes, and checks `is_current` at least once a second, as `Authority` does. It answers on its error stream:

```text
corvid-session: {"socket":3,"state":"active"}
corvid-session: {"socket":3,"state":"changed"}
corvid-session: {"socket":3,"state":"ended"}
```

`active` lets the upgrade through, and 401 is sent until it comes. `changed` makes the server authorize every subscription of the socket again. `ended` closes the socket with 1008. The cookie is written to standard input, never to the environment or to a line the server logs. The rule for when a session has changed stays in the runtime: the server only acts on the line.

### 3. The server carries the socket

The template turns on axum's `ws` feature and adds the socket route. It does what `serve_cmd/live/mod.rs` and `connection.rs` do at the transport level: the origin check, protocol negotiation, the 30-second heartbeat, close codes, and the 64-frame backlog after which a subscriber gets a fresh snapshot. These are the one part that is written twice, because the template cannot call `corvid-cli`. Every constant they use (the path, the protocol names, the close codes, the frame shapes, the backlog) comes from one runtime module that both `corvid serve` and the template read, as the forms script's constants do today. A test that runs both servers holds the behaviour to be the same.

The live client script is built by `live_assets::for_contract` in `corvid-cli`. It moves into `corvid-runtime`, where both servers can take it, as the forms script did.

## Across the tiers

- **Backend.** The same declaration, query, sharing and re-read of written rows serve a deployed binary, with one implementation in the runtime.
- **Interface.** A page with a live list works unchanged once deployed. The client script and the frames are the ones it already gets from `corvid serve`.
- **AI.** An assistant that changes data through a declared action is seen by everyone watching, deployed too. Its writes are commits like anyone's. Assistants watching typed state are not part of this; they get their own design.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Write the subscription engine (sharing, diff, frames) into the generated template | A second copy of `feed.rs` and `shared.rs` that would drift, which the single-source rule forbids. The template cannot call those crates, so the logic runs in the runner instead. |
| Let the generated server depend on Corvid's crates | The template builds from crates.io, and Corvid's crates are not published there. Publishing them, or building against a local source tree, changes how every server build works, so it is a separate decision. |
| Poll the database for changes | Neither `corvid serve` nor a built server would see changes sooner, and the two would behave differently. The commit line and the listening runner give the same events `corvid serve` acts on. |
| One long-lived runner per subscription | It holds one process per open page. Starting a runner per evaluation, shared across subscribers, keeps the cost at distinct queries × commits, as in [live at scale](live-at-scale.md). |

## Slices

Each slice ends with a test that subscribes to `corvid serve` and to the built server, commits through an action on each, and compares the frames each subscriber receives. Until a slice ships, what it covers is refused at build by name.

- [x] **1. An open live route.** Done 2026-12-19 on #1016. This slice covers:
  - commit lines from runners;
  - the listening runner on Postgres;
  - the live mode of the runner, with the shared key. The written-row re-read followed the same day: after a commit that names few rows, the runner reads only those under the query's condition (`written_keys_filter`, which the interpreter also calls) and places them in the previous rows (`merge_rechecked`), with the order the code generator writes from `RowOrder::of_live_query`;
  - the socket with `corvid.live.v1`, opened only for a signed-in session and closed when it ends, as above;
  - the client script served by both servers.

  It refused at build, by name: a `live` route that requires a signed-in caller, and a program that has both a live route and an action, because `corvid serve` would offer that program action calls over the socket (v2), and a built server that refused them would answer differently.
- [x] **2. A signed-in live route.** Done 2026-12-19 on #1016. A `requires` on a `live` route is checked by a runner when a page subscribes, and again when its session changes, as `corvid serve` checks it. The runner prints the caller it verified and the key the subscription shares an evaluation under, which names the caller only when the query reads `actor`. Each evaluation then runs as that caller, and no credentials reach it. A caller the policy refuses gets a `forbidden` frame, and a session with no signed-in caller closes the socket with 1008.
- [x] **3. Action calls over the socket (`corvid.live.v2`).** Done 2026-12-19 on #1016. A `call` frame runs the action through the answer a built server already gives `POST /actions/<name>`, with the opening's cookie, origin and host and the frame's CSRF token, and answers with the same frame as `corvid serve`. The action's record names the call's surface `live`, and a form call whose action returns its declared error carries the same `form_error`, which the runner words from `browser_answers`. The refusal of programs with an action is lifted.

## Out of scope

- SQLite commits made by another process. `corvid serve` does not see them either; widening both is on the [live at scale](live-at-scale.md) list.
- Joins and aggregates in `live`.

## Stability

No program that builds today changes, because every program with a `live` route is refused today. Nothing under `corvid serve` changes; the client script and the frame constants move into the runtime without changing.

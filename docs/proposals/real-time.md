# Real-time connections (B14)

**Status:** shared design agreed with F08 on 2026-11-25. RT-1 and RT-3 can start in parallel. The examples below specify the interface being built.
**Owners:** split by the owner on 2026-11-25. Backend and AI grammar and the table change streams: Claude Code (Windows session). The WebSocket transport in `corvid serve`, its protocol and the client libraries: Codex, with frontend F08.
**Roadmap:** [B14](../backend-ai-roadmap.md), with frontend F08; B29 (live shared state) builds on it.

## The problem

A screen that shows shared data goes stale the moment someone else changes it. Today a Corvid app can stream one agent's output to one caller (`-> json Stream<T>`, served as server-sent events), but it cannot keep a list of cards current while three people and an assistant move them. In other stacks that takes a WebSocket server, a message format, a pub/sub layer, a cache invalidation scheme and client code to reconcile it, each written by hand and each able to drift from the database.

## The idea

A real-time connection carries two things Corvid already has, so it adds no new programming model:

- **From the client: actions.** A person or an assistant changes data through a typed action (B10), with its permission, validation and conflicts. Over a live connection the call travels on the socket instead of a separate request.
- **To the client: changes to what it is looking at.** A `live` declaration names a table query. A subscriber receives the rows that match it now, then every committed change to those rows.

There are no message handlers to write, and no second place where permission or validation could differ from the action's.

## The proposal

```corvid
table Card:
    key card: Int
    board: Int
    column: String
    title: String where len_between(1, 120)

traces: none

server board_app:
    live "/boards/{board: Int}/cards" -> Card requires permission("board.view"):
        return Card.where(fn (c) -> c.board == path.board).order_by(fn (c) -> c.card)
```

`live` is one new word, written beside `route` in a `server` block. It has a path with parameters, the row type it delivers, the same `requires` clause routes use, and a body that returns one table query. The query uses the same `where` and `order_by` forms the database already runs.

A subscriber receives:

```text
Snapshot(rows)     the rows that match now, in the query's order
Added(row)         a committed insert, or a save that moved a row into the query
Updated(row)       a committed save of a row that still matches
Removed(row)       a committed delete, or a save that moved a row out of the query
```

These are the cases of a built-in `Change<Row>`. Each row carries its revision, so a client always knows which version it holds. A change is sent only after its transaction commits, so a subscriber never sees a write that an `atomic:` block later undid.

### What each tier gets

| Tier | Derived from the `live` declaration |
| --- | --- |
| Backend | The server matches each committed write against every open subscription's filter, using the query it already compiles to SQL. No pub/sub code, no cache. |
| Interface | `ui.live(board_app.cards, board)` (the agreed F08 binding) gives a typed, always-current list. The client applies `Added`, `Updated` and `Removed` by key and revision, so unaffected rows keep their identity, focus and selection (F05). |
| Assistants | Not exposed by default. A later B11 slice may let an action-holding assistant subscribe, declared in source like any exposure. |
| Contract | `corvid contract app` lists each `live` with its path, row type and permission, so the generated TypeScript client gets a typed subscription and a renamed column is a compile error in every caller. |

### Permission and tenancy

- `requires` is checked when a client subscribes, and again when the session changes: a signed-out or downgraded session closes its subscriptions.
- Which rows a subscriber sees is the query, nothing else. A query that reads the caller (`c.owner == actor.id`) is evaluated per subscriber. There is no channel name a client can guess to receive another tenant's rows.
- A row is checked against a subscriber's filter on the server before it is sent; the client is never trusted to filter.

### Slow subscribers and reconnect

- **Backpressure.** Pending changes for one subscriber are kept as the latest version of each row, by key. A slow client receives fewer, newer updates and never loses the final state, and the server's memory per subscriber is bounded by the rows it can see. This is lossless for state, so there is no policy to choose.
- **Reconnect.** A client that reconnects subscribes again and receives a fresh `Snapshot`. It keeps every row whose revision has not changed, so the screen does not flicker or lose focus. Resuming from a position in a change log is a later optimization with the same meaning.
- **Heartbeat.** The transport pings an idle connection and closes one that does not answer. The interval is part of the protocol, documented with it.

### Composition with the guarantees

- **Effects.** A `live` body is a read (`db_egress_read`). Pure functions and `@deterministic` agents still cannot run one.
- **Replay.** The snapshot query is recorded like any query. Changes are produced by recorded writes, so a replay of the writes reproduces the changes.
- **Conflicts.** A client that writes through an action still gets `Changed(current)` when it lost a race. A live list and a conflict show the same truth.
- **Scale.** One server process matches writes in memory. Several processes on one Postgres database share commits through `LISTEN`/`NOTIFY`, a named slice below, so the meaning does not change with the deployment.

## Alternatives considered

| Form | Why not |
| --- | --- |
| A `socket` declaration with `on open`, `on message`, `on close` handlers | A second programming model beside actions, where permission and validation are written again by hand and can drift from the action's. |
| Publish and subscribe to named channels (`publish("board:7", event)`) | Channel names are strings a client can guess, events are not tied to committed data, and a forgotten `publish` leaves screens stale. |
| Push the whole query result on every change | Simple but costly for large lists, and it resets client state on every change. |
| Server-sent events only | Already shipped for one-shot streams. They cannot carry the client's action calls, so a live screen would need a second connection. |
| `subscription`, `watch` or `stream` as the word | `live` is the shortest and reads as what it is: `live "/boards/{board}/cards" -> Card`. `stream` already means `Stream<T>`. |

## Slices

| Slice | What | Who |
| --- | --- | --- |
| RT-1 | `live` declarations: parse, check (one table query, a `requires` clause, path parameters typed), the contract entry | Claude Code |
| RT-2 | Change matching: each committed write produces `Change<Row>` events for the open subscriptions whose filter it meets, with coalescing by key, on SQLite and Postgres | Claude Code |
| RT-3 | The transport: one WebSocket per page in `corvid serve`, subscribe and unsubscribe messages, `requires` enforced on subscribe and on session change, heartbeat, reconnect with a fresh snapshot | Codex |
| RT-4 | The clients: the generated TypeScript client's typed subscriptions, and the Corvid browser binding (F08) | Codex |
| RT-5 | [Action calls over the live connection](live-action-dispatch.md), verified using Corvid forms and generated TypeScript | Codex, with Claude Code for B10 |
| RT-6 | Several server processes: Postgres `LISTEN`/`NOTIFY` carrying commits between them | Claude Code |

RT-1 and RT-3 can proceed in parallel once the grammar and the wire messages are agreed. RT-2 and RT-3 meet at one runtime interface, which RT-1 writes down: a subscription handle the transport opens and closes, and a stream of `Change<Row>` values it forwards.

## Frontend agreement and wire protocol

The shared declaration is `live`, with the four `Change<Row>` cases above. The Corvid binding is `ui.live(board_app.cards, board)`. The generated client uses the same contract entry and typed path arguments. One page connection can carry multiple subscriptions. Each component owns its subscription and releases it on unmount.

RT-3 uses the WebSocket subprotocol `corvid.live.v1` at `/.well-known/corvid/live`. One text frame carries one JSON object. The client chooses an id unique among its open subscriptions. Here is a subscription to board 7 and the server's initial reply:

```json
{"type":"subscribe","id":"cards","path":"/boards/7/cards"}
{"type":"snapshot","id":"cards","rows":[{"revision":"1","row":{"card":4,"board":7,"column":"todo","title":"Read"}}]}
```

Each line above is a separate frame. The row uses the contract's public JSON mapping. Its declared table key identifies it; the revision is encoded as a decimal string to preserve integer precision in JavaScript. The server installs the subscription and takes its snapshot at one consistent commit boundary, then delivers changes in commit order. For example:

```json
{"type":"change","id":"cards","kind":"updated","revision":"2","index":0,"row":{"card":4,"board":7,"column":"done","title":"Read"}}
{"type":"unsubscribe","id":"cards"}
```

An added or updated row carries its zero-based destination index in the ordered result after the change. A removed row carries its last visible row and the change revision, without an index. If coalescing would make ordered deltas ambiguous, the server sends a replacement snapshot. Clients reconcile snapshots by key and revision, remove absent keys, and keep unchanged row identities. A new connection subscribes again. Its first snapshot includes commits made while offline, followed by newly committed changes.

Use the existing server session and route permission rules. Match the browser origin at upgrade and check permission and row visibility on the server. On session change, stop delivery before reevaluation; discard queued data that is no longer authorized. A denied subscription or revoked permission gets an id-scoped `error` frame with code `forbidden` and closes that subscription. Unrelated authorized subscriptions can continue. An invalid frame closes the connection with 1002, an invalidated session with 1008, and a normal shutdown with 1000. The server sends a WebSocket Ping after 30 idle seconds and closes an unresponsive connection after another 30 seconds without a Pong. The browser handles Pong at the transport layer.

RT-1 supplies the contract entry and the runtime open/close handle described above. RT-2 supplies committed, filtered changes. RT-3 and RT-4 use those interfaces. RT-5 reuses B10's action contract when available. F08/F18 acceptance exercises a missed edit in the new snapshot and a subsequent live edit over the same subscription.

### RT-3 integration boundary

Serve resolves the compiled live declaration, converts its path arguments with
the HTTP route binder and enforces its own GET permission policy. The socket
owns each subscription's commit receiver. Serve registers the receiver before
running the ordered query with the verified actor and bound path, so commits
during the initial read are covered. It merges the written row revisions from
queued commits before calling the ordered RT-2 diff. A lagged receiver gets
a fresh snapshot. Releasing the id drops the receiver and any
outstanding query. Several subscriptions share the same socket.

Serve observes authority in the same SQLite store used by login and HTTP
authorization. A per-actor revision changes in the same transaction as a role,
actor or session change. The socket samples that revision around canonical
cookie validation and registration with the session watcher. Local authority
changes wake the socket immediately. It also checks at expiry and at one-second
intervals while idle, and guards each frame enqueue against a concurrent writer. This includes
writers in another serve process using the same durable session store.
A changed revision discards the old queries and rebuilds them with GET policy.
This requires no additional declaration or client message.

## Built in RT-1, and two points to agree

RT-1 shipped the declaration: it parses beside `route`, a body is checked to be one `return` of a query on the table it delivers (no `take`), a `live` is named by its path's last fixed segment (`cards`), unique in its server, and `corvid contract app` lists it under `live` with `name`, `path`, `path_params`, `row_type` and `policy`. Serve enables the transport for programs with an identity.

**The snapshot, for RT-3.** Each `live` lowers to a handler agent named `__live__<mangled path>` (`IrRoute::handler_agent`, with `response_kind: Live`), whose result is the snapshot: the query's rows, in its order, as `List<Row>`. RT-3 runs it exactly as it runs a GET route's handler, with the same `path` and `actor` arguments, so permission and row visibility are the route machinery's. RT-2 adds the change feed for an open subscription.

Frontend agreement for RT-3 and RT-4 (2026-11-25). Both tiers use the route parameter record and the declared parameter type. The example above shows the agreed syntax, built on 2026-11-26: the parser keeps the path as `"/boards/{board}/cards"` with `board: Int` in its parameters, so the router, the contract and a live subscription's path resolution see the plain form, and RT-3's path binding converts the segment through the same function an HTTP handler's does.

1. **Path parameters are read as `path.board`**, as a route reads them. A subscription handler receives the same path record as a route handler.
2. **Typed path placeholders** use the same syntax in `route` and `live`.
   In `"/boards/{board: Int}/cards"`, `path.board` is an `Int`. A segment
   that fails integer parsing is refused before the handler runs. An untyped
   `{board}` stays a `String`. The generated client takes its parameter types
   from the contract. A client subscribing to board 7 sends `/boards/7/cards`.

## Built in RT-2: the change feed RT-3 forwards

Two pieces in `corvid_runtime::tables`, and one loop RT-3 runs per subscription:

1. **`Runtime::subscribe_table_commits()`** returns a broadcast receiver of `TableCommit { database, tables, rows }`. A write outside an `atomic:` block is announced once it succeeds; an `atomic:` block announces the set of tables it wrote when it commits, and nothing when it rolls back; a conflict writes nothing and announces nothing. Clones of one `Runtime` share the feed, so every run a server makes feeds it. A receiver more than 1,024 commits behind gets `RecvError::Lagged`; the subscription then sends a fresh `snapshot`.
2. **`live_changes(previous, next, written)`** takes the rows a subscriber last received, the new ordered result, both as `LiveRow { key, revision, row }` (`LiveRow::from_json(row, keys)` builds one from the public JSON of a row), and the live's table's `WrittenRows` from the commits being handled (`commit.rows[table]`, merged across commits with `WrittenRows::merge`). It returns `Unchanged`, `Changes(Vec<LiveChange>)` or `Snapshot(rows)`. Changes put removals first, then walk the new result in order, adding or updating each row not already at its index, so a client that applies them in order holds the new result exactly (`apply_live_changes` is that client, and the tests hold the two together). When more changes than rows would be needed, it returns the snapshot instead, as the wire protocol allows. `LiveChangeKind::wire_name` gives `added`, `updated` and `removed`.
3. **A removal's revision** is the revision of the write that removed the row, which only the commit knows: a row saved out of the query is absent from the new result. Each `TableCommit` carries `rows`, for each table the key of every row written and the revision it reached (an insert reaches 1, a save the row's new revision, a delete the revision after the row's last). The interpreter computes each key with the public JSON encoder the snapshot uses, so the commit's key and `LiveRow::from_json`'s key agree by construction; a test holds them together for text keys and keys of two fields. When a removed row is not in `written`, as after `Lagged`, after a reconnect's empty commit, or for a cross-process commit whose rows did not fit in the 8000-byte notification, `live_changes` returns a snapshot rather than guess a revision.

The loop: after `subscribe` and the first `snapshot` (the `__live__<path>` agent run with the subscriber's `path` and `actor`), on each `TableCommit` whose `database` is the live's and whose `tables` include its table, run the snapshot agent again, convert its rows, call `live_changes`, send the result, and keep the new rows as `previous`. The database stays the one judge of which rows match and in what order; a commit that touches other rows produces `Unchanged`. Re-running the query on each relevant commit is the reference behavior; an incremental matcher that checks only the written rows is a later optimization (on the roadmap), tested against this one.

## Built for RT-3: watching a session

A live socket outlives the request that opened it, so it has to hear when its session ends or its authority changes. `SessionAuthRuntime::observe_session(raw_token, trace_id)` (in `corvid_runtime`) validates a session cookie's token and registers a watcher in one step, returning a `tokio::sync::watch::Receiver<SessionState>` that starts at `Active`. It must be called inside a Tokio runtime, which times the session's expiry.

| What happens | Published |
| --- | --- |
| Logout or `revoke_session` | `Invalid` |
| A role taken away (`revoke_actor_role` revokes the actor's sessions) | `Invalid` to every session of the actor |
| Rotation (`rotate_session`, including on a privilege change): the old token no longer works | `Invalid` |
| The session's expiry time passes | `Invalid` |
| A role granted, or the actor record updated (`upsert_actor`) | `Active`, so the socket re-checks each subscription |

`Invalid` is final; the client logs in again and reconnects. Validation and registration happen under the watcher lock, and every change writes the database before it notifies under that same lock, so a logout can never fall between the check and the registration. A session nobody watches leaves no entry behind. Serve uses `watch_session_cookie` to register this watcher and capture the durable revision in one validation. An invalid cookie at upgrade gets HTTP 401.

## Built in RT-6: commits shared between server processes

Several `corvid serve` processes on one Postgres database each have their own commit feed, so a write through one must reach subscribers connected to another.

- Every committed table write on Postgres also sends `pg_notify('corvid_commits', payload)`, where the payload is `{"origin", "schema", "database", "tables"}`. A write outside an `atomic:` block sends it once the write succeeds. An `atomic:` block sends it inside its transaction, just before `COMMIT`, so Postgres delivers it only if the block commits; a rolled-back block reaches nobody. The server stamps `current_schema()` itself, because a channel is shared by every schema of a Postgres database: two applications in two schemas never hear each other.
- **`Runtime::share_table_commits(database, location, tls)`** opens one listening connection (named `corvid commit listener <schema>` in `pg_stat_activity`, so an operator can tell which application each listener serves) and forwards commits that other processes made in its schema on that database into this process's feed. It skips its own, which it announced locally already, so a subscriber hears each commit once.
- If the listening connection drops, it reconnects at once and then with backoff up to 30 seconds. After reconnecting it announces a `TableCommit` with an **empty `tables` set**, meaning "any table in this database may have changed". **RT-3: treat an empty set as touching every live on that database** and re-run each one's snapshot query; `live_changes` then sends only what actually changed.
- If a write commits but its notification cannot be sent, the run fails loudly, saying the write committed. No subscriber silently misses it. If an `atomic:` block's notification fails, the block is rolled back and fails as a whole.
- RT-3 calls `share_table_commits` once at startup for each `engine: postgres` database that a `live` reads. SQLite databases stay per-process, because one SQLite file is served by one process.

## RT-4 client implementation boundary

In a child block, `for card in ui.live(board_app.cards, board):` takes its
row type and identity from the declaration. Use `ui.value(bind card.title)`
to display a field. A second `by` clause could disagree with the table key.
The component owns an ordered list and an inert row template. Its browser
module reads the same contract and applies the SDK's versioned row objects
to that template. Disconnecting the component releases its subscriber.

The client extension takes ordered `key_fields` from the table declaration
and publishes its record through the contract's ordinary `types` projection.
A live entry identifies its server so that two servers may both declare
`cards`. The generated caller uses `api.live.board_app.cards(board, observer)`
and returns the SDK's unsubscribe function. The component binding uses that
same route identity, path arguments and release operation.

The SDK can reconcile the public JSON rows in a snapshot using the ordered key
fields from the table declaration. For example, an Edit keyed by proposal and
shelf needs both fields even when two proposals contain the same shelf number.
Retain the row object when its key and decimal revision match. A replacement
snapshot determines the entire order and removes absent rows. The browser can
then reuse unaffected component state. This adds no assistant access.

The generated method passes those keys to the SDK. PR 46 sends a public
JSON row and a decimal revision, without a separate key. RT-2 owns delivery
from committed writes. Integration requires both a fresh snapshot containing
a missed edit and a later committed edit on the same subscription.

Run the independent SDK checks from the repository root with TypeScript and
Node installed:

```sh
tsc -p sdk/typescript/client --noEmit false --rootDir sdk/typescript/client/src --outDir sdk/typescript/client/target
node --test --test-isolation=none sdk/typescript/client/test/live.mjs
corvid contract ts-client sdk/typescript/client/test/boards.cor --out sdk/typescript/client/target/boards
tsc -p sdk/typescript/client/test/tsconfig.live.json
```

Inspect the public contract with
`corvid contract app sdk/typescript/client/test/boards.cor --out -`. Its
`Card` table has the composite key `board, card`. Keep F08 and F18 open until
the generated subscription and component binding pass against a committed stream.

On a build containing RT-3, run
`python scripts/verify_generated_live_client.py --cli <corvid> --channel msedge`.
The check uses RT-3's test login fixture and writes through a Corvid route.
It disconnects a browser, commits while it is offline and checks the fresh
snapshot and the next edit on the resumed socket. The same page renders the Corvid
child loop and checks the retained input, selection, focus and component
unsubscribe alongside the generated observer.

## Non-scope

- `take(n)` in a `live` query. Keeping a moving top-N correct needs the rows just outside the window; a later slice.
- Live queries that join tables. Queries cannot join yet.
- Live values that are not table rows, such as an agent's progress. `-> json Stream<T>` covers one caller today; a shared version is B29.
- Assistant subscriptions (B11).

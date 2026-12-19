# A built server serves a live route

Issue #957, slice 1 of [live routes in a built server](../docs/proposals/live-routes-in-a-built-server.md), on #1016.

`corvid build --target=server` refused every `live` route, so a page that stays current while others change the data could be deployed only with `corvid serve`. Now a built server serves a `live` route that lets anyone watch (`requires anyone`), and sends the same frames as `corvid serve`, byte for byte.

## How it works

The generated server cannot use Corvid's crates, so Corvid's logic runs in the route runner and the generated server only moves bytes, as the proposal said:

- **Commits.** A route runner writes each commit on a `corvid-committed:` line when its server asks. A long-lived listening runner forwards commits that other processes make on Postgres, through `share_table_commits`, the listener `corvid serve` uses.
- **An evaluation.** A runner started with `CORVID_LIVE` reads the rows the server last sent and the commits since. It decides whether they concern the query (`Watched`, `WrittenBatch`), runs it, and prints the rows, the snapshot and the frames (`live_wire::frames`) as text.
- **The session.** The listening runner checks a socket's origin (`live_socket::same_origin`) and watches its session (`WatchedSession`). These are the runtime's rules, which `corvid serve` now calls too.
- **The socket.** `live_socket_template.rs` is filled from `corvid_runtime::live_socket`'s constants. It follows `corvid serve`'s transport: the order of refusals, the heartbeat, close codes, one shared evaluation per path, the 64-step backlog, and reopening on a session change.

Six pieces moved out of `corvid serve` without changing what it does:
- what a query watches;
- the frames;
- reading a batch of commits;
- which frames follow a read;
- the watched session;
- the socket's constants, origin check and call refusals.

The live client script moved too, to `corvid_driver::live_script`.

## Decisions

- **A query is read whole after every commit.** Re-reading only the written rows uses the interpreter's filter. The frames are the same, so slice 1 reads the whole query, and the cheaper read is filed as a widening on the roadmap.
- **Whether a commit waits is decided after the read.** `corvid serve` checks whether a newer commit was already waiting once its read is done. So the runner prints the frames for both cases, and the server picks one when the runner ends.
- **The frames are written as text in the runner.** That keeps the field order `corvid serve` writes, so the server only puts the id in front.
- **The origin check runs in the runtime.** The listening runner answers it, rather than the template carrying a copy.

## Found on the way

- Every `live` must declare `requires` (E0701), so slice 1 is `requires anyone`, not an "open" route. The socket also needs a signed-in session under `corvid serve`, even for such a route; the proposal is corrected in #1022.
- A `requires anyone` query cannot read `actor` in a database condition, so the case where `corvid serve` would pass a non-optional caller there cannot be reached. The build refuses a live query that reads `actor`, as a guard.

## Tested

- `built_server_live::a_built_server_serves_a_live_route_as_corvid_serve_does`: both servers, seven frames compared byte for byte, and four refused openings (403, 400, 401, 401).
- `native_routes::a_built_server_refuses_the_live_routes_it_cannot_serve_yet`.
- `live_runner_exports` unit tests (6) and `live_socket_render` (1).
- `corvid-runtime` lib (836) and `corvid-driver` lib (290).
- `corvid serve`'s live unit tests (17) and `serve_smoke` (34), after each move.
- `cargo check --workspace --all-targets`.

## Not tested

- **Postgres.** The listening runner hearing other processes' commits is not run by a test; no test database is set up for it here.
- **Session changes on the built server.** A session that changes or ends while a socket is open has a test only under `corvid serve`.
- **Heartbeat and backlog.** The 30-second heartbeat and the backlog are not driven on the built server.

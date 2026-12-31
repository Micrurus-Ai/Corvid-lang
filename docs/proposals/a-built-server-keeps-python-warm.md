# A built server keeps Python warm

Status: proposed, 2026-12-26, reviewed by the backend and AI session the same day. This is slice 6 of [Python in a built program](python-in-a-built-program.md). The native session (Mac) builds both halves in one pull request: the runner and server side are its own, and the backend and AI session (Desktop) reviews the runtime side, where a Python call is sent.

## The problem

A built server answers each request in a route runner process of its own. A route that calls Python starts Python and imports the program's modules in that process, on every request. Slice 3 measured it: about 0.17 s per request, about six times a request without Python, for a program using the `statistics` module, on the debug runtime, over three runs ([how it was measured](../../dev-log/2026-12-26-a-built-program-runs-its-python.md)). A route that does nothing else answers in milliseconds, so the cost is most of the answer.

There is a second problem, about what a program means. Under `corvid serve`, one process holds Python for the whole server: a module is imported once, and what it keeps between calls (a loaded model, a cache, a counter) is still there for the next request. In a built server today each request starts a fresh Python, so the same module forgets everything between requests. A program that loads a model at import time works on both, but pays the load on every request when built. A program that counts calls in a module answers differently under `corvid serve` and when built. "Done means the interpreter and native code" asks for the same result, and today it is not the same.

## The design

**One Python host per server, only when the program calls Python.** A built server whose program imports Python starts one extra runner when it starts, with `CORVID_PYTHON_HOST=serve`. That runner loads the plugin and Python once and answers Python requests, one at a time, until the server stops. Route runners send their Python requests to it instead of loading Python themselves. A server whose program imports no Python starts no host, keeps no extra process and needs no Python installed, as today.

**What crosses the boundary is the plugin's own request.** The runtime already speaks to the plugin in one text request and one text reply. `python_plugin::request` is split so the text step can be sent elsewhere:

- `python_plugin::request_text(&str) -> Result<String, RuntimeError>` sends the request text and returns the reply text. Without a host it runs `send_here` through `on_python_thread`, as today. With a host (`CORVID_PYTHON_HOST_ADDRESS` set) it sends the text to the host and returns what the host sends back.
- `request` calls `request_text` and reads the reply, as it does now. Nothing is translated twice.
- The host answers each request it receives through `request_text`, so it reaches Python only on the one thread that loads Python (`on_python_thread`). A connection's own thread never calls `send_here`: Python 3.14 crashes a short-lived thread that called into Python when that thread exits, which #1413 fixed by giving Python its one thread. `send_here` stays private.

The conversion of Corvid values to Python and back, the error shape (`PythonError`), and the trace events stay where they are, in the route runner, written by the same code on both engines.

**What stays in the route runner.** Everything a request owns: the trace (`tool_call` and `tool_result` under the `python:` name), replay, the durable-job journal (`journal_lookup` answers a retried call before it reaches Python), budgets, approval (slice 5) and secrets handling. A replayed request is served from its trace and never reaches the host, as it never reaches the plugin today.

**Calls take turns, as under `corvid serve`.** `corvid serve` runs every Python call on one thread. The host does the same, so the two servers run Python with the same concurrency and the same module state. A server that needs Python calls in parallel is a widening below.

**Waiting counts.** Because calls take turns, a slow call holds up every route that calls Python. A route runner's deadline and budget cover the time its call waits for its turn, not only the time in Python: the runner's clock runs from when it sends the request. A runner that gives up, or is ended, before its answer comes stops waiting; the host still finishes that call, since it may already have had its effects, and drops the reply. That call's trace records it as not answered, as a call cut off by its deadline is recorded today.

**How a route runner reaches the host.**

- The server listens on `127.0.0.1` only, never on every address, on a port it picks at start.
- It gives each route runner the address and a token it generated at start, through the runner's environment (`CORVID_PYTHON_HOST_ADDRESS`, `CORVID_PYTHON_HOST_TOKEN`). The environment of a child process is readable only by its user, as the session store already is.
- A connection opens with the token, compared in constant time. One that does not is closed without an answer.
- Each request and each reply is framed by its length, with a size cap. A frame over the cap is refused with an answer that says so, and the connection is closed.
- Loopback TCP works the same on Linux, macOS and Windows, which a Unix socket does not.
- The host never logs a request's text or a reply's text: arguments and answers can hold secrets.

**When the host fails.**

- A call that was sent to the host and had no answer when the host stopped is never sent again. It may already have had its effects (a write, a payment), so it answers as a Python outage of the kind a missing Python is today (`RuntimeError::PythonUnavailable`, ending with "the Python host stopped while answering this call"), caught by `try` as any runtime-call outage is.
- The server starts the host again each time it stops, for as long as the server runs (until 2026-12-30: once, so a server whose Python crashed twice in its life answered every later call with an outage). The first new start is at once; while hosts stop within a minute of their start, each next one waits longer, up to a minute. Only a call that never reached the old host goes to the new one. If the host cannot be started again, the call is the same outage.
- `os._exit` in a function ends that call, with an error in the server's log, and not the server. The same holds under `corvid serve`. **Approved by the owner in writing, 2026-12-31.** Asked "May #1662 merge? It stops one Python call from shutting down the whole server", with three other questions, the owner answered "yes to all four". It is a change of meaning ([stability](../stability.md)): in a server, `os._exit` ends the call that made it and not the process. Three programs in this repository import Python, and none calls `os._exit`, so none behaves differently.
- A restarted host starts with fresh module state. `corvid serve` never has this case: when its Python goes, the whole server goes with it. So module state lasts between requests for as long as the host lives, and after a restart it starts fresh. The server writes each restart to its own error stream, without any request text.
- A route runner never falls back to loading Python itself: that would quietly change the program's module state between requests (refuse, never degrade).

**Starting.** The host runs the existing start check (`emit_runtime_start`) when it starts, so a server whose Python is missing or mismatched refuses to start, as a route runner's check already makes it. A route runner's own per-request check (`CORVID_PYTHON_CHECK=1`) is not needed when a host is running, because the host made it.

## Is this declared in source?

No. Under "No hidden defaults", a consequential policy is declared. Keeping Python warm has no security, privacy, tenancy, cost or access consequence a developer must choose: it makes a built server do what `corvid serve` already does. The one behavior it changes, module state lasting between requests, moves the built server to the interpreter's behavior. That is a fix to a divergence, not a new policy. It still gets its own heading in the release notes, because a program that relied on a fresh module per request would see a change ("Do not break what people built", rule 2).

## Using all three tiers

- **The backend** gains the speed: a Python route answers without starting Python.
- **The interface** gets nothing new to draw, but a form that calls a Python-backed action answers about as fast as any other.
- **An assistant** calling the same action through its grant gets the same speed and the same module state as a person, because both go through the same route runner and the same host.

## Alternatives considered

1. **Keep route runners started ahead of time, each with Python loaded** (a pool waiting for requests). This hides the start cost but keeps a fresh Python per request, so module state still differs from `corvid serve`. It also needs a pool size, which is a cost choice the source would have to declare. Rejected: it fixes the speed and leaves the divergence.
2. **Run routes inside the server process.** This would end the runner-per-request design, which isolates one request's crash from the others. Far larger, and it gives up isolation. Rejected.
3. **A Unix socket in the server's private folder.** Not available the same way on Windows. Loopback with a token is one design for all three systems.

## Slices

1. **The host and the forwarding**, one pull request: `request_text` and the host mode in the runtime, the server starting the host only for a program that imports Python and passing it the address and token, the framing, the token check, and the one restart. Held by one test that runs a program whose Python module counts its calls. Under `corvid serve` and as a built server, three requests answer 1, 2, 3 on both; today the built server answers 1, 1, 1. The same test replays a recorded request and asserts the host received nothing for it. Then the timing again, written down with how many runs, on what machine, on what date.

## Widening, on the list

- **A durable run's Python.** Checked 2026-12-27: a durable run (an action asked with `Prefer: respond-async`) is a route runner on a built server, so it reaches the host, as it shares one Python under `corvid serve`. `corvid jobs run` is a separate worker with its own Python on both engines, so it is no divergence. Held by `a_durable_run_shares_the_routes_python_on_both_servers`. An earlier version of this page said `corvid serve` runs its job queue in its own process; it does not.
- **Parallel Python.** Several hosts, each its own process with its own module state, chosen by a number declared in `corvid.toml`, since a module that keeps state then holds a copy per host. Until then calls take turns, as under `corvid serve`.

## Out of scope

- `corvid serve`, whose answers this does not change.

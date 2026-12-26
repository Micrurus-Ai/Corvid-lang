# A built server keeps Python warm

Status: proposed, 2026-12-26. This is slice 6 of [Python in a built program](python-in-a-built-program.md). The runner and the server side are the native session's (Mac); the runtime side, where a Python call is sent, is the backend and AI session's (Desktop).

## The problem

A built server answers each request in a route runner process of its own. A route that calls Python starts Python and imports the program's modules in that process, on every request. The backend and AI session measured about 0.17 s per request for this. Slice 3 writes the measurement down with how it was taken; this slice waits for that record and cites it. A route that does nothing else answers in milliseconds, so the cost is most of the answer.

There is a second problem, about what a program means. Under `corvid serve`, one process holds Python for the whole server: a module is imported once, and what it keeps between calls (a loaded model, a cache, a counter) is still there for the next request. In a built server today each request starts a fresh Python, so the same module forgets everything between requests. A program that loads a model at import time works on both, but pays the load on every request when built. A program that counts calls in a module answers differently under `corvid serve` and when built. "Done means the interpreter and native code" asks for the same result, and today it is not the same.

## The design

**One Python host per server.** The built server starts one extra runner when it starts, with `CORVID_PYTHON_HOST=serve`. That runner loads the plugin and Python once and answers Python requests, one at a time, until the server stops. Route runners send their Python requests to it instead of loading Python themselves.

**What crosses the boundary is the plugin's own request.** The runtime already speaks to the plugin in one text request and one text reply (`python_plugin::send_here`). A route runner that has a host sends that same text to the host, and the host hands it to its plugin through the same `send_here` and sends the reply back unchanged. Nothing is translated twice. The conversion of Corvid values to Python and back, the error shape (`PythonError`), and the trace events stay where they are, in the route runner, written by the same code on both engines.

**What stays in the route runner.** Everything a request owns: the trace (`tool_call` and `tool_result` under the `python:` name), replay, the durable-job journal (`journal_lookup` answers a retried call before it reaches Python), budgets, approval (slice 5) and secrets handling. A replayed request is served from its trace and never reaches the host, as it never reaches the plugin today.

**Calls take turns, as under `corvid serve`.** `corvid serve` runs every Python call on one thread (`python_plugin.rs`: one long-lived Python thread per process). The host does the same, so the two servers run Python with the same concurrency and the same module state. A server that needs Python calls in parallel is the widening below.

**How a route runner reaches the host.** The server listens on a loopback port it picks at start, and gives each route runner the address and a token it generated at start, through the runner's environment (`CORVID_PYTHON_HOST_ADDRESS`, `CORVID_PYTHON_HOST_TOKEN`). A connection that does not open with the token is closed without an answer. Loopback TCP works the same on Linux, macOS and Windows, which a Unix socket does not. The environment of a child process is readable only by its user, as the session store already is.

**When the host fails.** A host that has stopped is started again once, as the run-check runner is (`run_receipts_template.rs::ask_checker`). A Python request that cannot be answered after that is a Python outage of the kind a missing Python is today (`RuntimeError::PythonUnavailable`, "this program calls Python, and …", ending with what stopped the host), caught by `try` as any runtime-call outage is. It never silently falls back to loading Python in the route runner: that would quietly change the program's module state between requests (refuse, never degrade).

**Starting.** The host runs the existing start check (`emit_runtime_start`) when it starts, so a server whose Python is missing or mismatched refuses to start, as a route runner's check already makes it. The route runners' own per-request check (`CORVID_PYTHON_CHECK=1`) is no longer needed when a host is running, because the host made it.

## Is this declared in source?

No. Under "No hidden defaults", a consequential policy is declared. Keeping Python warm has no security, privacy, tenancy, cost or access consequence a developer must choose: it makes a built server do what `corvid serve` already does. The one behavior it changes, module state lasting between requests, moves the built server to the interpreter's behavior. That is a fix to a divergence, not a new policy. It is still written in the release notes under its own heading, because a program that relied on a fresh module per request would see a change ("Do not break what people built", rule 2).

## Using all three tiers

- **The backend** gains the speed: a Python route answers without starting Python.
- **The interface** gets nothing new to draw, but a form that calls a Python-backed action answers about as fast as any other.
- **An assistant** calling the same action through its grant gets the same speed and the same module state as a person, because both go through the same route runner and the same host.

## Alternatives considered

1. **Keep route runners started ahead of time, each with Python loaded** (a pool waiting for requests). This hides the start cost but keeps a fresh Python per request, so module state still differs from `corvid serve`. It also needs a pool size, which is a cost choice the source would have to declare. Rejected: it fixes the speed and leaves the divergence.
2. **Run routes inside the server process.** This would end the runner-per-request design, which isolates one request's crash from the others. Far larger, and it gives up isolation. Rejected.
3. **A Unix socket in the server's private folder.** Not available the same way on Windows. Loopback with a token is one design for all three systems.

## Slices

1. **The host and the forwarding** (both sessions, one pull request): the host mode in the runtime, the forwarding in the Python call path, the server starting the host and passing the address and token, and restarting it once. Held by one test that runs a program whose Python module counts its calls: under `corvid serve` and as a built server, three requests answer 1, 2, 3 on both. Today the built server answers 1, 1, 1. Then the timing, written down with how many runs, on what machine, on what date.
2. **Parallel Python** (later, on the list): several hosts, each its own process with its own module state, chosen by a number declared in `corvid.toml`, since a module that keeps state then holds a copy per host. Until then calls take turns, as under `corvid serve`.

## Out of scope

- Job workers. A job worker already loads Python once per worker process and keeps it.
- `corvid serve`, whose answers this does not change.

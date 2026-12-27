# A built server keeps Python warm

Slice 6 of [Python in a built program](../docs/proposals/python-in-a-built-program.md); design in [a built server keeps Python warm](../docs/proposals/a-built-server-keeps-python-warm.md), reviewed by the backend and AI session. Readiness 392 and 394 are filed with it.

## What changed

A built server answers each request in a route runner of its own, and each one that called Python started Python and imported the program's modules: about 0.17 s a request, about six times a request without Python (the slice-3 measurement: the `statistics` module, the debug runtime, three runs). And because each request started a fresh Python, a module's state did not last between requests, where under `corvid serve` it does. A counter module answered 1, 1, 1 on a built server and 1, 2, 3 under `corvid serve`.

Now a built server whose program imports Python keeps one Python host, a runner started once with `CORVID_PYTHON_HOST=serve`, and every route runner sends its Python calls there.

- **Runtime.** `python_plugin::request_text` is split out of `request`: without a host it hands the plugin's request text to the plugin on Python's one thread, as before; a route runner given a host sends that same text to the host. The host answers each request through the same `request_text`, so it reaches Python only on its one Python thread. `answer_for_host` turns an outage in the host into a reply of its own kind, and the route runner turns it back into the same error (`PythonUnavailable`, `Marshal`), so `try` treats it alike on both servers.
- **The wire** (`corvid_runtime::python_host`). Loopback only. The runner sends a token of at most 64 bytes, and the host answers ready, busy or refused before the runner sends the call, so a call that fails before "ready" never ran anything and may be sent again, and one that fails after is never sent again. Each call and reply is framed with a 64 MiB limit; token and request each get ten seconds to arrive; at most 64 calls are held at once, and past that a runner is told busy and tries again until its route's deadline. The token is compared in constant time and nothing logs a request, a reply or the token.
- **Server.** The server runs the Python check, then starts the host, before any thread starts, so every runner inherits its address and token. When the host stops, the server says so and starts it once more where it listened; that host starts with fresh module state. A program with no Python import starts no host and needs no Python.

## Decisions

- **One host, one call at a time,** as `corvid serve` runs Python. Several hosts would give each a copy of a module's state, a choice the source would have to declare (394).
- **A token from the host, kept by the server.** The first host makes the token with the system's random source and prints it once to the server; a restarted host is given the same one, so runners already started still reach it.
- **The forwarding point is the plugin's own text,** so nothing is translated twice and the trace, replay and the job journal stay in the route runner.
- **Not declared in source.** Keeping Python warm has no security, privacy, tenancy, cost or access consequence to choose: it makes a built server do what `corvid serve` already does.

## Found on the way

- A built server's job worker still loads Python for itself, where `corvid serve` shares one Python with its routes (392).
- A request recorded by a built server is replayed through `corvid replay` on the interpreter, so the host never sees a replay.

## Tested

- `a_python_module_keeps_its_state_between_requests_on_both_servers`: a counter answers 1, 2, 3 on both servers; the second request's recording replays to its answer with Python out of reach, and the server's next answer is 4; the server's log holds no token.
- `a_server_with_no_python_import_starts_no_host`.
- `python_host`'s nine tests: a call through the host, an outage coming back as the same outage, loopback only, a wrong token refused by name, no host, a token frame of 1 GiB or 65 bytes dropped unheld, a frame over the limit, busy and a retry answered, and tokens.
- `a_host_side_outage_is_the_same_outage_for_the_route_runner`, the driver's build tests (the Python check, then the host, then listening), and two built-server tests that compile a server without warnings.

## Not tested

- A host that stops and is started again: no test finds the host's process portably. The restart is written to the server's error stream.
- The timing with the host, which is measured and written here once the test has run on CI's machines.
- Windows; CI runs it.

## Stability

A program whose Python module keeps state between calls answers differently on a built server: its state now lasts between requests, as under `corvid serve`. This goes in the release notes under its own heading.

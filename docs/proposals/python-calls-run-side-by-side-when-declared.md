# Python calls run side by side when the project says so

**Status:** proposed, for readiness item 394. Not built. It touches `corvid serve`'s Python (Desktop's area) and a built server's host (Mac's), so both sessions review it before it is built.

## What is wrong

Both servers run one Python call at a time. `corvid serve` sends every call to its one Python thread. A built server sends every call to its one Python host ([a built server keeps Python warm](a-built-server-keeps-python-warm.md)). One slow call, such as a model loaded from disk or a long computation, holds up every route that calls Python. A server whose work is mostly Python uses one core, however many the machine has.

Threads would not help. Python runs one thread's Python code at a time, so calls on threads in one process still take turns for anything but waiting on input and output. Python built without that lock (3.13's free-threaded build) is not what most people install, and most packages do not support it yet. Running side by side means several processes.

## Why it must be declared

Several processes means several copies of what a module keeps: a counter, a cache, a loaded model. With one host, a module that counts its calls counts every call the server gets. With four hosts, it counts about a quarter of them in each, and two requests in a row can see different counts. Memory grows by one copy of every loaded model per host.

That changes what a program means, and what it costs to run. So under the rule on hidden defaults the project says how many, and the server never picks a number from the machine's cores:

```toml
# corvid.toml
[python]
hosts = 4
```

Leaving `hosts` out keeps one host, which is not a policy choice: it is what a Python module means in every other Python program, one copy of its state. Asking for more is the declaration.

## The design

1. **`[python] hosts = N`**, from 1 to 64. A value outside that, or not a whole number, refuses to start and names it, on both servers.
2. **The cost, said where `hosts` is documented:** every host imports the program's modules. A module that loads a model holds N copies in memory and pays N loads when the server starts.
3. **Starting.** A built server starts N hosts, each its own runner process with its own token-protected port, as the one host starts today. Each runs the start check. If any host fails it, the server refuses to start and names which host and why.
4. **Picking a host, one rule in `python_host`** used by both servers. A route runner is given every address. It asks each host in turn for a call it can start now and sends its call to the first that can. When every host is busy, it waits in the line of the host its request falls to (its request number, counted modulo N), and that host answers its line in the order the calls arrived. The wait counts toward the request's time limit ([a request's time limit is declared](a-request-time-limit-is-declared.md)), as it does today. A host whose line is full answers `BUSY`, and the runner tries again as today.
5. **What a program may assume.** With more than one host, two calls in one request can reach different hosts, so a module's cache or counter is no longer one thing. The Python guide states the rule: "with `hosts` above 1, a module's state is per host; keep shared state in a table." Each Python call's trace event records which host answered (its number, from 1), so a surprising answer can be explained. The field is new and optional, so older traces still read. Replay never reaches a host, so it is unchanged.
6. **When a host fails.** Each host is started again once, as the one host is today. A call that was in flight on a host that stopped is never sent again. The other hosts keep answering. A host that cannot be started again is left out: the server carries on with the rest, writes a line on its error stream, and `/readyz` names the missing host in its detail. A server whose every host is gone answers each Python call as a Python outage, as a missing Python is today.
7. **`corvid serve` starts N hosts the same way** when `hosts` is more than 1. Each is `corvid` itself, started in host mode, through the same `corvid_runtime::python_host` code a built server uses. With one host, `corvid serve` keeps its Python in its own process, as now, so nothing changes for a project that does not declare it.
   This moves where a crash lands. At one host, a crash in Python (a fault in a C extension) takes all of `corvid serve` down, as it does today. With more than one, it takes down one host, which is started again. That difference is acceptable and is stated in the guide.
8. **Where a host's output goes.** What Python prints goes to the server's own output on both servers: a host's standard output after its first line (which carries its address and token, never shown) to the server's standard output, and its error stream to the server's error stream. `corvid serve` with one host already prints there. A built server's host today reads its error stream and drops it, a difference filed as readiness 432 and fixed in slice 2.
9. **Where `hosts` does not apply.** A program run with `corvid run`, or built as a program, has one process and no hosts: a `hosts` above 1 is ignored there with a warning that names it, so it is never taken as applying. A library build refuses a `hosts` above 1 by name, since a library has no host of its own. A built server's job worker uses the route's hosts once a durable run shares them ([#1452](https://github.com/Micrurus-Ai/Corvid-lang/pull/1452)).

## Alternatives

- **The number of cores by default.** It is fast on a big machine, but the same program then means something different on a laptop and a server, and memory grows with the machine. Rejected under the rule on hidden defaults.
- **Threads in one host.** Calls still take turns under Python's lock. Rejected.
- **A host per route.** It gives state per route, which no Python program expects, and does not help a server whose load is one busy route. Rejected.
- **Python built without its lock (free-threaded CPython, 3.13t).** It would run calls side by side in one process with one module state. But it is not the build most people install, and many C extensions do not support it yet. Rejected for now; it is the stronger answer once it is the usual build.
- **Subinterpreters.** Several interpreters in one process, each with its own state. Many C extensions refuse to load in them. Rejected for now, for that reason.
- **Sending a request's calls to the same host each time (sticky).** A request's calls would see one state, but two requests still would not, and one busy request would block a host. It adds a rule to learn without making state shared. Rejected; a program that needs shared state uses a table.

## The three tiers

- **Backend:** Python-heavy routes use the machine's cores, at a declared memory cost.
- **Interface:** pages backed by Python stay fast under load. Nothing new is drawn.
- **AI:** an assistant's calls go through the same routes and hosts as a person's, at the same speed. The application contract does not need the number.

## Interpreter and native code

One test runs both servers with `hosts = 2`. It proves the calls overlap without timing them, since a bound on elapsed time is unreliable on a busy machine. Each of two requests calls a Python function that writes a file of its own, then waits (with a timeout) for the file the other call writes. Both can finish only if both run at once. With `hosts = 1`, the same test fails by timing out, which shows it fails without the change. A second test sends a module's counter through two hosts and checks that both servers keep a count per host, so what the guide says is held.

## Timing

This is a widening, not something the launch needs. The proposal lands now. It is built after the fixes from the architecture review and the remaining differences between the two servers.

## Slices

1. `[python] hosts` read once in the runtime, refused when invalid, and listed by `corvid doctor`.
2. Built servers: N hosts, the rule that picks one, the host's number in the trace, and a host's output passed on (432) (Mac).
3. `corvid serve`: N hosts in host mode when declared (Desktop), with the test above run on both servers.

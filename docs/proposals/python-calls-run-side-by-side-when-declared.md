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
2. **A built server starts N hosts** at start, each its own runner process with its own token-protected port, as the one host starts today. A route runner is given every address. It sends each call to the first host free, and waits its turn when all are busy. Waiting still counts toward the route's limit, as it does today.
3. **`corvid serve` starts N hosts the same way** when `hosts` is more than 1. Each is `corvid` itself, started in host mode, through the same `corvid_runtime::python_host` code a built server uses. With one host, `corvid serve` keeps its Python in its own process, as now, so nothing changes for a project that does not declare it.
4. **One rule picks the host,** in `python_host`, called by both servers. A host that stops is started again, as today, and only that host's module state starts fresh.
5. **What a program can rely on, stated in the guide:** with more than one host, a module's state is per host, and a call goes to whichever host is free. A program that needs one shared state keeps it in a table, not in a module.

## Alternatives

- **The number of cores by default.** It is fast on a big machine, but the same program then means something different on a laptop and a server, and memory grows with the machine. Rejected under the rule on hidden defaults.
- **Threads in one host.** Calls still take turns under Python's lock. Rejected.
- **A host per route.** It gives state per route, which no Python program expects, and does not help a server whose load is one busy route. Rejected.
- **Sending a request's calls to the same host each time (sticky).** A request's calls would see one state, but two requests still would not, and one busy request would block a host. It adds a rule to learn without making state shared. Rejected; a program that needs shared state uses a table.

## The three tiers

- **Backend:** Python-heavy routes use the machine's cores, at a declared memory cost.
- **Interface:** pages backed by Python stay fast under load. Nothing new is drawn.
- **AI:** an assistant's calls go through the same routes and hosts as a person's, at the same speed. The application contract does not need the number.

## Interpreter and native code

One test runs both servers with `hosts = 2` on a route that calls a Python function sleeping half a second. Two requests sent at once answer in under one second on both, and in about one second with `hosts = 1`. A second test sends a module's counter through two hosts and checks that both servers keep a count per host, so what the guide says is held.

## Slices

1. `[python] hosts` read once in the runtime, refused when invalid, and listed by `corvid doctor`.
2. Built servers: N hosts and the rule that picks one (Mac).
3. `corvid serve`: N hosts in host mode when declared (Desktop), with the test above run on both servers.

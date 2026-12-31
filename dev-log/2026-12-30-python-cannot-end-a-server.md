# Python cannot end a server

Readiness 1179, from the third round of testers. A Python function that called `os._exit` stopped `corvid serve` for everybody, with nothing in its log.

## What changed

- **`os._exit` ends its own call on both servers.** The person who asked is told that the request failed, as for any stop. The log says that `os._exit` was called in a server. The next request finds the same Python, with what its modules held. A process that Python forked still ends itself, and so does a program run with `corvid run` or built.
- **A crash in a Python package says where it happened.** Python's own `faulthandler` writes the file, line and function of each frame to the error stream before the process goes. It writes no values. A crash cannot be undone in the process it happens in, so `corvid serve`, which holds Python inside itself, still ends.
- **A built server starts its Python again each time it stops.** It did so once in the server's whole life. After a second crash, even months later, every call to Python failed until someone restarted the server. Now the first new start is at once, and while Python keeps stopping within a minute of its start, each next one waits longer, up to a minute.

## Decisions

- **An error for the call, not an exit of the server.** `os._exit` means "this process, now", and a function that a server calls does not own the process. A built server already went on without its Python, so the two servers now agree.
- **It never gives up.** A limit on the number of starts turns a passing fault into one that lasts until a person acts. The longer waits keep a Python that cannot start from filling the log.

## What it alters in this repository

The stability page asks that a change of meaning is run against this repository's own programs first. Three programs here import Python: the market watchlist, the text statistics API and the refund bot. No Python file in the examples, recipes and templates calls `os._exit`, so none of them behaves differently.

## The approval

**Approved by the owner in writing, 2026-12-31.** Asked "May #1662 merge? It stops one Python call from shutting down the whole server", with three other questions, the owner answered "yes to all four". It is a change of meaning ([stability](../docs/stability.md)): in a server, `os._exit` ends the call that made it and not the process. Three programs in this repository import Python, and none calls `os._exit`, so none behaves differently.

## Tested

On Linux, on `corvid serve` and as a built server: a function that calls `os._exit` fails its own request and the next request finds the module's state; a forked process still ends itself; a crash is named in the log; and a built server's Python answers again after each of three crashes in a row. The older tests of Python kept warm, of its output, of its exceptions and of secrets in the log pass. Both new tests fail on the code before the change: the server is gone without an answer, and the log says nothing of the crash. Not tested: Windows and macOS.

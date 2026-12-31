# Python cannot end a server

This page is the record the next release's notes copy. It is not a release's notes by itself.

## What a correct program sees

**A Python function that calls `os._exit` ends its own request, not the server.** Under `corvid serve` it stopped the server for everybody, with nothing in the log. On a built server it stopped Python. The request is now answered as any failed request is, and the log says that `os._exit` was called. A program run with `corvid run` or built still ends.

**What to do:** nothing, unless you used `os._exit` to stop the server on purpose. Stop the server from outside instead.

## Fixed

- **A crash inside a Python package names the Python line it happened on** in the log of either server. `corvid serve` holds Python inside itself, so it still ends.
- **A built server starts its Python again each time it stops.** It did so once in the server's whole life, and after a second stop every call to Python failed until the server was restarted. While Python keeps stopping within a minute of its start, the server waits longer before each new start, up to a minute.

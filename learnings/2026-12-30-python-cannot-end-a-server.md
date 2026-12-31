# Python cannot end a server

A Python function that calls `os._exit` ends its own call, not the server, on `corvid serve` and on a built server. If a Python package crashes, the server's log names the Python line it happened on. A built server then starts Python again, each time and not only the first; `corvid serve` holds Python inside itself, so it ends.

See [Python from Corvid](../docs/guides/ffi-python.md).

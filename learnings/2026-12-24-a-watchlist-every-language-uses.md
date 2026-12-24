# An example that Python, TypeScript and an assistant share

[Market watchlist](../examples/market_watchlist/README.md) shows one Corvid app used from other languages. It calls your Python code and an outside MCP tool as typed functions, and a person, a Python script, a TypeScript program and an assistant use its two actions.

Its `check_clients.py` is a command you can copy: it writes the generated clients again and runs mypy, pyright and `tsc`, so a field you rename in Corvid is reported at each line of Python and TypeScript that still uses the old name.

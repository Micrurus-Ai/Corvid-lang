# A built server's log hides secrets as `corvid serve`'s does

When a request fails, the server logs the cause for the operator. Since #1515, `corvid serve` replaces every secret it knows in that line: a key read from the environment, a value the program marked secret, the password in an address.

A server built with `corvid build --target=server` now does the same. Its log replaces the password of every address, and the program's runners replace every secret the process knows before they write.

The built server's own lines, and what Python writes to its error stream, also hide the value of every environment variable whose name says it holds a secret (one that is, or ends in, `KEY`, `TOKEN`, `SECRET` or `PASSWORD` after a `_` or `-`), by the rule the runtime follows.

Two limits remain. A key inside an environment address's query (`?api_key=`) is not hidden in the built server's own lines yet. And under `corvid serve`, what an imported Python function writes to its error stream reaches the log as written.

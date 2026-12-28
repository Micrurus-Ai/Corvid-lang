# A built server's log hides secrets as `corvid serve`'s does

When a request fails, the server logs the cause for the operator. Since #1515, `corvid serve` replaces every secret it knows in that line: a key read from the environment, a value the program marked secret, the password in an address.

A server built with `corvid build --target=server` now does the same. Its log replaces the password of every address, and the program's runners replace every secret the process knows before they write.

One limit remains. The built server's own start-up lines, and what Python writes to its error stream, have only address passwords replaced. A key from the environment that Python prints is not replaced yet.

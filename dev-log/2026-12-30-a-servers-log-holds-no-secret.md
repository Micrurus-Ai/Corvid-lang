# A server's log holds no secret

Readiness 833. A log is read and shared, and an error quotes what it was given: an address, a path, a provider's answer. A built server has replaced the process's secrets in every line since 28 December (item 635). `corvid serve` did so in one line, the one for a failed request. Sixty other lines of its own, and about thirty the runtime writes for either server, printed the error as it was.

## What changed

- The writer the native bridge used, `say!`, is now the runtime's (`corvid_runtime::log_line`), and `corvid serve` writes with it too. It replaces every secret the process knows and the password of any address, by the rule traces use.
- One test in each crate reads the sources and fails when a line is written past it. What is written past it on purpose is data another process reads, each marked by its constant.

## Left as it is

- The checker's findings printed before a server starts show the program's own source, as `corvid check` does.
- What an imported Python function prints to its error stream still reaches `corvid serve`'s log unread (item 738).
- A secret the process has not been told of, and whose variable is not named like one, cannot be recognised (item 835).

## Tested

On Linux. A server whose folder for traces cannot be made quotes the path in its error. With a variable named like a secret inside that path, the old code printed it, and the line now says `<redacted>`. The runtime's library tests, the command line's unit tests, the smoke tests, the failure pages and served traces pass.

## Not tested

Windows and macOS here; CI runs them. A live error from a real Postgres or a real provider was not looked at in a log.

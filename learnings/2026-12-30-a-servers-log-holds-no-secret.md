# Secrets are replaced in every line of a server's log

`corvid serve` and a built server write each log line through one writer, which replaces what it knows to be secret with `<redacted>`: provider keys, sign-in secrets, the password of an address, and the value of a variable named like a secret (`..._TOKEN`, `..._PASSWORD`). Name your own secrets that way, so they are recognised.

What a Python function writes to `sys.stderr` goes through the same writer, so a traceback that quotes a key is safe to log. Three things are not covered: what Python prints to its standard output, what a C extension or a program Python starts writes itself, and a secret in a variable whose name does not say so. See [the release note](../docs/releases/next-a-servers-log-holds-no-secret.md).

What a Python function prints also reaches a log file or a pipe now, a line at a time. Before, it was shown only on a terminal.

# Secrets are replaced in every line of a server's log

`corvid serve` and a built server write each log line through one writer, which replaces what it knows to be secret with `<redacted>`: provider keys, sign-in secrets, the password of an address, and the value of a variable named like a secret (`..._TOKEN`, `..._PASSWORD`). Name your own secrets that way, so they are recognised.

Two things are not covered: what an imported Python function prints itself, and a secret in a variable whose name does not say so. See [the release note](../docs/releases/next-a-servers-log-holds-no-secret.md).

# `corvid act` fails when the action returns an error

`corvid act` exits 1 when the action returns its declared error, so a script stops. The error is on standard output as JSON and on standard error in words. See [the command line reference](../docs/reference/cli.md).

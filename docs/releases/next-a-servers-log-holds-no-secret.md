# A server's log holds no secret

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**Every line `corvid serve` or a built server writes to its log now has the process's secrets replaced with `<redacted>`.** In 0.2.7-beta.2 and earlier, neither replaced any. An error printed whatever it quoted: a password in an address, a token in a path. The nightlies replaced them in a built server's log from 2026-12-28, and in one line of `corvid serve`'s, the one for a failed request.

**Who is affected:** anyone who keeps or shares a server's logs.

**What to do:** if such a log was shared, look in it for your secrets, and change any you find.

**What a Python function writes to `sys.stderr` is included**, on both servers: a `print`, a `logging` line or a traceback. A line is written to the log once Python ends it.

**Still not replaced:** what Python prints to its standard output, what a C extension or a program Python starts writes to the error stream itself, and a secret in a variable whose name does not say it is one.

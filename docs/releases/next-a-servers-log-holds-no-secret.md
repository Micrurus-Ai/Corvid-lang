# A server's log holds no secret

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**Every line `corvid serve` or a built server writes to its log now has the process's secrets replaced with `<redacted>`.** In 0.2.7-beta.2 and earlier, neither replaced any. An error printed whatever it quoted: a password in an address, a token in a path. The nightlies replaced them in a built server's log from 2026-12-28, and in one line of `corvid serve`'s, the one for a failed request.

**Who is affected:** anyone who keeps or shares a server's logs.

**What to do:** if such a log was shared, look in it for your secrets, and change any you find.

**Still not replaced:** what an imported Python function prints itself, and a secret in a variable whose name does not say it is one.

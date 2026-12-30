# `corvid serve`'s log holds no secret

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**Every line `corvid serve` writes to its log now has the process's secrets replaced with `<redacted>`.** Before, only the line for a failed request did. An error in another line, such as a store that could not be opened, printed whatever it quoted: a password in an address, a token in a path. A built server already replaced them.

**Who is affected:** anyone who keeps or shares the logs of `corvid serve`.

**What to do:** if such a log was shared, look in it for your secrets, and change any you find.

**Still not replaced:** what an imported Python function prints itself, and a secret in a variable whose name does not say it is one.

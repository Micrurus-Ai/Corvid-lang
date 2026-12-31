# A key that ends in a line break is hidden

An automated review of #1635 said that a key ending in a line break, as a key read from a file does, still reached a server's log when Python printed it. The comment was right, and the change had been merged without anyone reading it.

A secret was looked for exactly as the environment holds it. Python's error stream hands the log a line without its last line break, so a printed key of several lines was one character short, and nothing was replaced. A program that tidies a key with `strip()` did the same to every other record.

## What changed

- **A secret is also found without the white space around it,** in every log line, trace and record, since all of them ask one set. The whole of it is still matched first, so a trace that holds it whole is written as before and older traces replay.
- **A password after a replaced user name is replaced too.** In `postgres://user:password@host`, a user name that is itself a known secret became `<redacted>`, and its `<` was then taken for the end of the address, so a password the runtime had not seen before stayed. This was a finding on #1515.

## Tested

On Linux: the two-server test of what Python writes now uses a key that ends in a line break, printed whole and tidied. It fails on the code before the change, on `corvid serve`, and passes after on both servers. The redaction tests pass, two of them new. Not tested: Windows and macOS.

A key printed one line at a time, by the program itself, is still not recognised: each line alone is not the secret.

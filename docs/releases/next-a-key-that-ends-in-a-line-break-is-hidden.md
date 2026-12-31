# A key that ends in a line break is hidden

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A secret is replaced in logs and traces without the white space around it too.** A key read from a file usually ends in a line break. Printed from Python, or tidied by the program, it no longer matched and reached the log or trace whole. A password in an address is also replaced when the user name before it was.

**Who is affected:** anyone whose secrets hold white space at an end, such as signing keys in an environment variable.

**What to do:** look in logs and traces you kept or shared for such a key, and change any you find.

# A built server starts in little memory

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A built server no longer needs as much free memory as its handlers file is long in order to start.** It read the whole file into memory to check that it was the one it was built with. On a machine short of free memory, such as just after a large build, a start could take over a minute. It now reads the file a piece at a time, and makes the same check.

**What to do:** build the server again on this release.

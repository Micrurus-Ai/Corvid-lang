# A refused database connection says why

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**When a PostgreSQL database cannot be connected to, the message gives the reason.** A wrong password was reported as "db error", and a server that was not there as "error connecting to server". They now read "the server refused: password authentication failed for user \"app\"" and "error connecting to server: Connection refused". `corvid serve`, `corvid run`, built programs and `corvid migrate` say the same. A password is never shown.

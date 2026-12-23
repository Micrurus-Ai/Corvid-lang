# A server names the database file it looked for, and makes none

This page is a line for the next release's notes. It is not a release's notes by itself.

When `corvid serve` or a built server refuses to start because a table is missing from a SQLite database, the refusal now ends with the full path of the database's file and, for a relative `location`, the directory it was read from: the directory the server was started in. A table no longer makes its database's file, so a server started in the wrong directory no longer leaves an empty database there. `corvid migrate up` still makes the file. Where a relative location is read from has not changed.

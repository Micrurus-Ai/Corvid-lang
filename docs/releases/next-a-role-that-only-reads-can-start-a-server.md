# A role that only reads can start a server

## Fixed

**The check of a PostgreSQL database at the start finds a table's key also for a role that may only read it.** Such a server was refused with "`...` is declared the key but is not the stored key", though it was.

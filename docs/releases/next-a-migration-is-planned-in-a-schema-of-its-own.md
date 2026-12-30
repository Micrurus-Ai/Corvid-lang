# A migration is planned in a schema of its own

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Added

**`corvid migrate plan --in-its-own-schema` plans a PostgreSQL migration in the program's own database.** Before, a plan needed an empty scratch database, so a person with one database was stuck at the second migration. The plan works inside a schema it creates, in a transaction it rolls back, and refuses a migration that would reach outside that schema. `--in-schema NAME` uses an empty schema you made instead. `--scratch` is unchanged.

**A gap in a sequence's numbers after a refused plan:** a migration refused partway through may already have advanced a live sequence, for example by calling `nextval`. PostgreSQL never rolls a sequence back, so that sequence's next number skips. The rest of the database is as it was, and the refusal names the sequence. A migration that calls `setval`, which could set a live sequence back, is refused before anything runs.

## Fixed

**A plan reads the embedding record table only from its own schema.** With another schema later on `search_path`, a record table there was read as the plan's own.

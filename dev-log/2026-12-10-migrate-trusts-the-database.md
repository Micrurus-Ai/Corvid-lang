### `corvid migrate` reads what was applied from the database, not from a file beside it

**Why.** Found by running the outsider brief a second time. To start over, the database file was deleted. `corvid migrate up` answered "desk.sqlite is up to date: 1 migration applied, none pending", and created nothing. `corvid serve` then refused to start because the table was missing, and named `corvid migrate up` as the fix. There was no way out without knowing to delete `target/corvid-migrations.json`.

The cause: the history is kept in the database, in `_corvid_migration_history`, and copied to a state file. When a database had no history table, the file was used instead. That was meant for a database migrated before the history was kept in it. It also matched a new, empty database, for which the file is another database's history.

**What changed.** On SQLite and Postgres:
- a database that holds no table has had nothing applied; its history is empty, and the file is not used;
- a database file that does not exist yet has had nothing applied either;
- a database that holds tables and no history is still read from the file, as before.

When the file lists migrations and is not used, the command says so on stderr, so applying them again is no surprise.

**Decisions.**
- *The database is the record.* The Postgres path already said so in a comment ("The file is a copy; the database is the record"). The reading side now holds to it.
- *No tables, not "no history table", is the test.* It separates a new database from an older one exactly, with no flag for the person to pass.
- *A missing database's history is empty for `status` too.* It used to report the file's migrations as applied to a database that did not exist.
- Three tiers: this is the command line and the database; it is what makes the server's "run `corvid migrate up`" true after a database is replaced.

**An existing test changed.** `migrate_status_reports_changed_missing_duplicate_and_out_of_order_drift` set up a state file and no database, and expected the file to be read. It now makes the database the file belongs to: one with a table and no history.

**Proof.** `migrate_trusts_the_database`:
- a deleted database: `status` reports the migration as still to apply and notes the unused file; `up` applies it and the table is back; the next `up` is up to date with no note;
- an empty database file, which is what a server leaves behind when it opens a deleted database: `up` applies from the start.

The old behaviour was seen with the CLI built from main before the change ("up to date" after the deletion). The migrate tests and the serve tests that migrate first pass.

**Not tested here.** The Postgres rule is the same two lines and runs only in CI, where no test empties a schema that has a state file. The new tests were not run against the old code; the old answer was seen by hand.

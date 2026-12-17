### A test has a database of its own

**Why.** `corvid test` ran a test's table operations against the database the application uses. A test that added a row, run twice, left two rows in a person's data. Three AI testers building their own applications met it in one day: one wrote no such test, one removed its test rows with another tool, one found its row on the live page (issue #700, market readiness item 157, under wrong results).

**What this change does.**
- Under `corvid test`, every table operation is sent to a database made for the one test: a file in the temporary directory holding the program's declared tables with no rows, removed when the next test starts or the run ends. The application's database is never opened.
- The tables are made from the declarations, by the statements `corvid migrate plan` writes for an empty database, so a test runs before any migration is planned.
- A table in a Postgres database is refused, by name, and is never run against the application's database.
- One place decides where a table's database is (`Runtime::located`), for a single operation and for an `atomic:` block alike.

**Changed from the proposal while building.** The proposal said "in memory". An `atomic:` block opens a connection of its own, and a database in memory is not shared between connections, so it is a temporary file. The proposal says so now.

**Tested.** Five new tests run `corvid` as a person would: a test that adds a row, run twice, leaves the application's database file byte for byte as it was and the application still sees its own one row; a test runs before any migration and creates no database; three tests each start from no rows, with a numbered key at 1; a stale save is a conflict and a failed `atomic:` block undoes its first write, as in the application; a Postgres table is refused with the message. Before the change the first of these is the fault itself, shown on the published 0.2.4 with the same program. Around it, 80 tests of the table runtime, the test runner, approvals in tests, the browser views' tests and the first run pass. On Linux.

**Not tested.** Windows and macOS, which CI runs; there a database file still open when its test ends may stay in the temporary directory until the system clears it. A program with embedding columns under a test. Evals, which run through the same runner and get the same database.

**For the release notes.** A change to what a correct program's tests do, with its own heading: a test that relied on rows already in the application's database now starts from none.

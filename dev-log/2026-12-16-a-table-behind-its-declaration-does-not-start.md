### A table behind its declaration does not start the server

**Why.** `corvid serve` refuses to start while a declared table is missing, and names the commands that create it. A column added in the source, with its migration not applied, was not caught: the server started, reads answered, and the first write was a `500` whose log said `table Item has no column named note` and nothing about a migration. An AI tester building its own application listed it as a place a person gives up (issue #722, readiness item 181).

**What this change does.** Before it listens, `corvid serve` asks each declared table for its declared columns. A table that lacks one refuses the start: "table `Ticket` of database `desk` has no column `note` yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`". It reads no row.

**Found while building.** The first probe was `SELECT "note" FROM "Ticket" LIMIT 0`, and SQLite answered with no error: it reads a quoted name it cannot find as a piece of text. The probe asks through the table's alias (`stored."note"`), which SQLite refuses. The new test caught this: the server it expected to refuse had started.

**Tested.** A new test with the real `corvid`: migrate, add a column in the source, and the server refuses to start naming the table and column; after `migrate plan` and `migrate up` it starts and answers. It failed against the first probe and passes now. The two tests of a missing table still pass. A unit test holds that the column named is the one the engine points at, for SQLite's and Postgres's wording, and never another name in the text. The five checks that drive real servers over real tables (the board in Chromium, the demo, the film's frames, the reading list, actions against screenshots) pass, so no table that is as declared is refused. On Linux.

**Not tested.** Postgres itself: its wording is held by the unit test and the probe was not run against a server. A column declared `renamed from` whose migration is not applied, which is refused as lacking the new name, as it should be.

**Still open.** The stored column's type against the declared one. A changed type is caught by `corvid migrate plan` and not at start.

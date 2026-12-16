# A test has a database of its own

**Status:** decided 2026-12-16. The first slice is built; the second (Postgres) is open. Market readiness item 157, under wrong results.

## The problem

`corvid test` runs a test's table operations against the database the application uses.

```corvid
table Loan:
    key id: Int numbered
    item: String

agent lend(item: String) -> Int:
    return Loan.add(item).id

test lending_adds_a_loan:
    assert lend("Tent") >= 1
```

Run twice, this leaves two rows in the application's database. Confirmed on 0.2.4. Three AI testers building their own applications met it on the same day: one saw it coming and wrote no such test, one found its test rows in its data and removed them with another tool, one found its test row on the live page.

Two things are wrong. A person's data is changed with nothing said. And the part of a program that most needs a test, the part that writes, is the part people stop testing.

## The design

**A test never opens the application's database.** Under `corvid test`, each table lives in a database made for the test and thrown away after it.

- **Made from the source.** The database holds the tables the program declares, as `corvid migrate plan` would create them in an empty database: every column, key, `unique` rule and numbered key. No migration files are read, so a test runs before a migration is planned, and what it runs against is always what the source says.
- **Empty at the start of every test.** A test adds what it needs. Tests do not see each other's rows and can run in any order.
- **Thrown away.** The database is a file in the system's temporary directory, made for the one test and removed after it. It is a file and not memory because an `atomic:` block opens a connection of its own, which a database in memory does not share.
- **The same operations.** `add`, `get`, `save`, `delete`, `where`, `atomic:`, revisions and conflicts run as they do in the application, through the same code, on SQLite.

Nothing is written in the test to ask for this. The example above passes on every run and the application's rows are as they were.

### A program on Postgres

A table whose database is `engine: postgres` cannot be given an in-memory copy that behaves as Postgres does (vector columns, its own types, its own conflicts). A test that reaches such a table is **refused**, by name:

```text
test `lending_adds_a_loan` reaches table `Loan` in the Postgres database `shop`.
A test does not run against the application's database, and a test database for
Postgres is not built yet. Test the parts that do not reach the table, or use an
`engine: sqlite` database for the tests' program.
```

It is a refusal and not a fallback to the application's database: that would be the fault this proposal removes.

### What a test can still reach

`std.db`'s `db_open(path)` opens the file the program names, and a test that calls it writes that file, as a test that calls `io_write` writes a file. The testing chapter says tests are not sandboxed for files, and will say that tables are.

## Is this a hidden default?

The rule is that a consequential choice with several reasonable policies is declared in source. Here there are not several: running a test against the application's data is not a policy a careful author picks, it is the failure. A refusal that removes a failure mode is the design, like checked arithmetic. So the safe behaviour needs no line.

The opposite is not offered in this proposal. A test that must read the application's real rows (a check of production data) is a different tool, and if it is built it will be a line the test writes, such as `database: the application's`, never the default.

## What is not chosen, and why

- **A copy of the application's database for each test.** Tests would pass or fail by what happens to be in a person's data, and a large database would be copied for every test.
- **One database for the whole run.** Tests would depend on their order.
- **Roll each test back at its end.** It needs the application's database open and written to, and one crash leaves rows behind. `atomic:` blocks inside the test would also nest in a way SQLite does not do.
- **A setting in `corvid.toml` naming a test database.** A second file to forget; a missing setting would have to mean either the real database (the fault) or a refusal (worse than doing the right thing).
- **Read the migration files.** A test could not run before migrations are planned, and a test would run against the last planned schema, not the source in front of the author.

## The three tiers

- **Backend.** One place decides which database a table operation opens. Under a test it is the test's own.
- **Interface.** A test of an action behind a form (`form_for(add_loan, ...)`) now tests the write a person's form makes, without touching what the page shows them.
- **AI.** An assistant's action is the same action, so the same test covers it. A coding assistant that runs `corvid test` after each change can no longer damage the data of the application it is working on, which matters more for an agent than for a person: it runs tests far more often.

## Stability

Read against [what may change, and how you will be told](../stability.md).

This changes what a correct program's tests do: a test that relied on rows already in the application's database now starts from none. It gets its own heading in the release notes. No syntax changes, and nothing outside `corvid test` changes.

## Slices

1. **SQLite.** Under `corvid test`, a table operation opens the test's own database, made from the program's declarations and empty at the start of each test. A table on Postgres is refused by name. Tests: a test that adds a row leaves the application's file unchanged, byte for byte, and is not even opened; two tests each start from no rows; a numbered key starts at 1 in each; a conflict and an `atomic:` block behave as in the application; a Postgres table is refused with the message above. The testing chapter says so.
2. **A test database for Postgres.** Declared in source, on a server the author names for tests; the widening of slice 1's refusal.

## Out of scope

Evals, which run through the same runner, get the same database in slice 1; nothing else about them changes. Files and `std.db` handles stay as they are.

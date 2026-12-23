# A server says which database it opened

**What was weak.** A SQLite `location` that is relative is read from the directory a program is started in. Started from another directory, `corvid serve` and a built server opened `desk.sqlite` there, which made an empty file, and then refused to start because the tables did not exist, telling the person to run the migrations. They never named the file they had opened. The open part of readiness item 232.

**The change.** The design is in [the proposal](../docs/proposals/a-server-says-which-database-it-opened.md).
- `DbHandleRegistry::open_existing` opens a SQLite file only if it is there. Table operations and `atomic:` blocks open their database through it (`Runtime::open_sqlite_for_tables`), so a table never makes its database's file. `std.db`'s `db_open` keeps making the file it is asked for. `:memory:`, an empty location and a `file:` address open as before.
- The new `tables/database_file.rs` holds the one wording: which file a database is, or that it has none, with the directory a relative location was read from and both ways out (start from the directory that holds the database, or make it from the project's directory with `corvid migrate up --database` and the full path; a bare `corvid migrate up` finds the database only in a project laid out with `corvid.toml`, so the path is named).
- `TablePresence` does not open a SQLite file that is missing: every table in it is missing. Its refusal ends with a line naming the file of each SQLite database a missing table is in. `corvid serve`, `corvid jobs run`, a built server and a built job runner all call it, so they say the same line.
- A table operation outside the start check (under `corvid run`, say) on a missing file says the table does not exist, the commands, and then the same words about the file.

**Alternatives.** Reading a relative location from the project's directory, or from the directory a built binary sits in, was considered and not built. It changes which file a working program opens, a built server is often run on a machine without the project, and every other tool reads a relative path from the current directory. If wanted, it is a declared form in the `database` block, which is grammar and a change of meaning, so it needs the owner's written word first. The proposal says so.

**Stability.** No program that worked stops working: a table on a database with no file could never be used. A server that used to leave an empty file behind no longer does, and `corvid migrate up` still makes the file. PostgreSQL is untouched: its location is never opened as a file and never named, since a connection string can hold a password.

**Tested.** See the pull request: the new two-server test seen failing before the change and passing after, the runtime's unit tests, every test that holds the refusal's words, `cargo check --workspace` and the corpus.

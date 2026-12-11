### A key the table numbers

**Why.** Launch plan, task 2; market readiness, item 97. Corvid had no way to ask a table for a row number, so programs invented one. The README's own example used `count() + 1`, which gives a used number after any delete; the first AI tester wrote `max(id) + 1`, which two requests at once can both get.

**What changed** ([proposal](../docs/proposals/a-key-the-table-numbers.md)).
- `key id: Int numbered` on a table's one key, and `Card.add(...)`, which takes the row's other fields and returns the stored row.
- `add` returns the row when the table has no `unique` rule and a `Result` when it has one, so no program writes an arm for a refusal that cannot happen, and adding a `unique` line later points the compiler at every `add`.
- One statement stores the row and the database gives the number, so two writers never get the same one. The database layer now reports the row id of the row a statement inserted, read under the lock the statement ran under.
- The planner writes `INTEGER PRIMARY KEY AUTOINCREMENT` for the key, which is what keeps SQLite from giving a deleted row's number again.
- `add` is recorded as `table:Card.add`; a replay returns the same row and opens no database. The new row is named to live subscriptions like any other write.
- Compile errors with what to write: `numbered` off the key, on a `String`, or on a key of several fields (`E0618`); `insert` on a numbered table and `add` on a plain one (`E0619`).

**Design paths tried and refused.** A separate counter table, and reading the number back in a second statement: each either costs several statements per row or lets two requests read the same number. Asking for the number first and inserting with it was closer, and still two round trips.

**Narrowings, each refused by name and in the reference.** PostgreSQL (compile error). A table with `Secret` columns (compile error: a sealed column is sealed to its row's key, which a numbered row does not have until stored). A table that already exists (refused at the first `add` of a run, by reading how the table was created; the planner does not yet see the difference). Bringing rows in with their old numbers.

**Three tiers.** One statement and no race on the backend. A form built from the input type has no number field to show. An assistant calling the action that adds a row is never asked for an id.

**Tested.** `a_key_the_table_numbers` (six tests): numbers 1, 2, 3 with the second deleted and the third still 3, and a later run carrying on at 4; `add` as a row and as a `Result` with `Taken`; a field's rule refusing an added row before anything is stored; a replay with the database removed seeing the number the run was given; each misuse's message; a table created before its key was numbered refused by name. With the migration, table, undo and docs tests on the merged branch (51), the grammar drift test, and 1,895 unit tests.

**Not tested.** Two requests at once against a served application: the guarantee rests on the statement, and no test races two writers. Inside an `atomic:` block. PostgreSQL's and sealed columns' compile errors have no test of their own.

**Found, not fixed here (one task at a time).** A row built in code that breaks its field's rule is refused with the rule in its raw form (`must be len_between(1, 40)`), where a request's refusal says it in words. To file.

**Next in the plan.** The README's example and the board starter use `add` (with the breadth test and the board work).

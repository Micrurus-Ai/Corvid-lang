# Say which migration rolled back

Use one rollback report for SQLite and PostgreSQL. The transaction
remains with each engine. Print success only after it returns, then
the original fields about the starting history. The name comes from
that history so an operator can check exactly which migration ran.
Use the same database label as the other migration commands.

The SQLite regression failed on the old field-only dry run. It also
checks a missing file, failed SQL, a committed rollback and an empty
history. Retrying a failed history export has its own sentence since
the previous attempt already changed the database.
